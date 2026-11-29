//! Port of electron/httpGet.cjs: GET JSON and download files with capped hangs.
//!
//! - JSON requests time out after 10 s (whole request); downloads after 20 s with no data.
//! - After two transport failures in a row, calls fail at once with `Offline` until
//!   `reset_net_state()`, so a dead Modrinth can't stall a launch mod by mod.
//! - `abort_inflight()` (the Cancel button) stops every request and blocks new ones until reset.
//! - Downloads go to `<dest>.part` and are renamed when complete, so an interrupted download
//!   never leaves a truncated jar where a good one is expected.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::sync::watch;
use tokio::time::{Instant, timeout_at};

pub const JSON_TIMEOUT: Duration = Duration::from_millis(10_000);
pub const DOWNLOAD_IDLE: Duration = Duration::from_millis(20_000);
const FAILURE_LIMIT: u32 = 2;
const MAX_REDIRECTS: u32 = 8;
const USER_AGENT: &str = "X-Client/1.0";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetError {
    Cancelled,
    Offline,
    Timeout,
    RequestStatus(u16),
    DownloadStatus(u16),
    TooManyRedirects,
    Json(String),
    Transport(String),
}

impl NetError {
    /// Same codes the Node errors carry in `err.code`.
    pub fn code(&self) -> Option<&'static str> {
        match self {
            NetError::Cancelled => Some("LAUNCH_CANCELLED"),
            NetError::Offline => Some("MODRINTH_OFFLINE"),
            NetError::Timeout => Some("ETIMEDOUT"),
            _ => None,
        }
    }
}

impl std::fmt::Display for NetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NetError::Cancelled => write!(f, "Launch cancelled"),
            NetError::Offline => write!(f, "Modrinth is not responding"),
            NetError::Timeout => write!(f, "Request timed out"),
            NetError::RequestStatus(s) => write!(f, "Request failed ({s})"),
            NetError::DownloadStatus(s) => write!(f, "Download failed ({s})"),
            NetError::TooManyRedirects => write!(f, "Too many redirects"),
            NetError::Json(e) => write!(f, "{e}"),
            NetError::Transport(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for NetError {}

static ABORTED: AtomicBool = AtomicBool::new(false);
static FAILURES: AtomicU32 = AtomicU32::new(0);
static OFFLINE_NOTED: AtomicBool = AtomicBool::new(false);
/// Bumped by `abort_inflight`; every request in flight watches it.
static CANCEL: LazyLock<watch::Sender<u64>> = LazyLock::new(|| watch::channel(0).0);

static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        // Redirects are followed by hand for downloads (like Node) and not at all for JSON.
        .redirect(reqwest::redirect::Policy::none())
        // Node ignores HTTP_PROXY; so do we, or the two would reach different hosts.
        .no_proxy()
        .build()
        .expect("http client")
});

/// Shared async runtime for network work. GPUI code awaits the JoinHandles it hands back.
pub fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("xclient-net")
            .enable_all()
            .build()
            .expect("tokio runtime")
    });
    &RT
}

pub fn reset_net_state() {
    ABORTED.store(false, Ordering::SeqCst);
    FAILURES.store(0, Ordering::SeqCst);
    OFFLINE_NOTED.store(false, Ordering::SeqCst);
}

pub fn is_modrinth_offline() -> bool {
    FAILURES.load(Ordering::SeqCst) >= FAILURE_LIMIT
}

/// True once per outage, so launch logs the skip message a single time.
pub fn take_offline_notice() -> bool {
    is_modrinth_offline() && !OFFLINE_NOTED.swap(true, Ordering::SeqCst)
}

pub fn abort_inflight() {
    ABORTED.store(true, Ordering::SeqCst);
    CANCEL.send_modify(|n| *n += 1);
}

fn note_failure(err: NetError) -> NetError {
    if matches!(err, NetError::Cancelled | NetError::Offline) {
        return err;
    }
    let n = FAILURES.fetch_add(1, Ordering::SeqCst) + 1;
    if n >= FAILURE_LIMIT { NetError::Offline } else { err }
}

fn note_success() {
    FAILURES.store(0, Ordering::SeqCst);
}

fn reject_if_blocked() -> Result<(), NetError> {
    if ABORTED.load(Ordering::SeqCst) {
        return Err(NetError::Cancelled);
    }
    if is_modrinth_offline() {
        return Err(NetError::Offline);
    }
    Ok(())
}

/// Run `fut` unless Cancel is pressed first (now or while it runs).
async fn cancellable<T>(fut: impl Future<Output = Result<T, NetError>>) -> Result<T, NetError> {
    let mut rx = CANCEL.subscribe();
    tokio::select! {
        r = fut => r,
        _ = rx.changed() => Err(NetError::Cancelled),
    }
}

fn transport(err: impl std::fmt::Display) -> NetError {
    NetError::Transport(err.to_string())
}

fn build_get(url: &str, defaults: &[(&str, &str)], headers: &[(String, String)]) -> reqwest::RequestBuilder {
    let mut req = CLIENT.get(url);
    let mut map = reqwest::header::HeaderMap::new();
    for (k, v) in defaults.iter().map(|(k, v)| (k.to_string(), v.to_string())).chain(headers.iter().cloned()) {
        if let (Ok(name), Ok(value)) = (
            reqwest::header::HeaderName::from_bytes(k.as_bytes()),
            reqwest::header::HeaderValue::from_str(&v),
        ) {
            map.insert(name, value); // later entries (the caller's) override defaults
        }
    }
    req = req.headers(map);
    req
}

/// GET and parse JSON. Does not follow redirects. Status >= 400 is an error but not a
/// connection failure (it doesn't count toward offline).
pub async fn request_json(url: &str, headers: &[(String, String)], timeout: Duration) -> Result<Value, NetError> {
    reject_if_blocked()?;
    let deadline = Instant::now() + timeout;
    let work = async {
        let req = build_get(url, &[("User-Agent", USER_AGENT), ("Accept", "application/json")], headers);
        let fetch = async {
            let res = req.send().await.map_err(transport)?;
            let status = res.status().as_u16();
            let body = res.bytes().await.map_err(transport)?;
            Ok::<_, NetError>((status, body))
        };
        let (status, body) = match timeout_at(deadline, fetch).await {
            Err(_) => return Err(note_failure(NetError::Timeout)),
            Ok(Err(e)) => return Err(note_failure(e)),
            Ok(Ok(v)) => v,
        };
        note_success();
        if status >= 400 {
            return Err(NetError::RequestStatus(status));
        }
        serde_json::from_str(&String::from_utf8_lossy(&body)).map_err(|e| NetError::Json(e.to_string()))
    };
    cancellable(work).await
}

/// `fetch(url, { method, body, signal: AbortSignal.timeout(...) })` then `res.json()`, as code
/// that calls `fetch` directly does (no offline counter, no Cancel). Errors carry fetch's
/// wording: "fetch failed" for a transport error, `on_status(status)` for a non-2xx answer.
pub async fn fetch_json(
    url: &str,
    post_json: Option<String>,
    headers: &[(String, String)],
    timeout: Duration,
    on_status: impl Fn(u16) -> String,
) -> Result<Value, String> {
    let work = async {
        let mut req = match &post_json {
            Some(_) => CLIENT.post(url),
            None => CLIENT.get(url),
        };
        for (k, v) in headers {
            req = req.header(k.as_str(), v.as_str());
        }
        if let Some(body) = post_json {
            req = req.body(body);
        }
        let res = req.send().await.map_err(|_| "fetch failed".to_string())?;
        let status = res.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(on_status(status));
        }
        let body = res.bytes().await.map_err(|_| "fetch failed".to_string())?;
        serde_json::from_str(&String::from_utf8_lossy(&body)).map_err(|e| format!("JSON: {e}"))
    };
    match tokio::time::timeout(timeout, work).await {
        Ok(r) => r,
        Err(_) => Err("The operation was aborted due to timeout".into()),
    }
}

/// GET following up to 8 redirects (`Location` resolved against the current URL), as a
/// hand-rolled Node `http.get` loop does. `Err` is the message the Node code would reject with.
async fn get_following(url: &str, headers: &[(String, String)]) -> Result<(reqwest::Response, String), String> {
    let mut current = url.to_string();
    for _ in 0..=8 {
        let mut req = CLIENT.get(&current);
        for (k, v) in headers {
            req = req.header(k.as_str(), v.as_str());
        }
        let res = req.send().await.map_err(|e| e.to_string())?;
        let status = res.status().as_u16();
        let location = res.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()).map(str::to_string);
        match location {
            Some(loc) if (300..400).contains(&status) => {
                let base = reqwest::Url::parse(&current).map_err(|e| e.to_string())?;
                current = base.join(&loc).map_err(|e| e.to_string())?.to_string();
            }
            _ => return Ok((res, current)),
        }
    }
    Err(format!("Too many redirects for {url}"))
}

/// GET following redirects: the final status and body, like `fetch(url, { redirect: 'follow' })`
/// then `arrayBuffer()`.
pub async fn get_bytes_following(url: &str, headers: &[(String, String)]) -> Result<(u16, Vec<u8>), String> {
    let (res, _) = get_following(url, headers).await?;
    let status = res.status().as_u16();
    let body = res.bytes().await.map_err(|e| e.to_string())?;
    Ok((status, body.to_vec()))
}

/// GET JSON following redirects; `Request failed (<status>) <url>` for an error status.
pub async fn get_json_following(url: &str, headers: &[(String, String)]) -> Result<Value, String> {
    let (res, _) = get_following(url, headers).await?;
    let status = res.status().as_u16();
    let body = res.bytes().await.map_err(|e| e.to_string())?;
    if status >= 400 {
        return Err(format!("Request failed ({status}) {url}"));
    }
    serde_json::from_str(&String::from_utf8_lossy(&body)).map_err(|e| format!("JSON: {e}"))
}

/// Download following redirects into `<dest>.part`, renamed when complete. Gives up after
/// `idle` without data (`Download timed out: <url>`); `Download failed (<status>) <url>` for an
/// error status. Doesn't touch the Modrinth offline counter.
pub async fn download_following(url: &str, dest: &Path, headers: &[(String, String)], idle: Duration) -> Result<(), String> {
    let part = part_path(dest);
    let result = async {
        let (mut res, current) = get_following(url, headers).await?;
        let status = res.status().as_u16();
        if status >= 400 {
            return Err(format!("Download failed ({status}) {current}"));
        }
        if let Some(dir) = dest.parent() {
            tokio::fs::create_dir_all(dir).await.map_err(|e| e.to_string())?;
        }
        let mut out = tokio::fs::File::create(&part).await.map_err(|e| e.to_string())?;
        loop {
            let chunk = match tokio::time::timeout(idle, res.chunk()).await {
                Err(_) => return Err(format!("Download timed out: {current}")),
                Ok(Err(_)) => return Err("aborted".to_string()),
                Ok(Ok(c)) => c,
            };
            let Some(chunk) = chunk else { break };
            out.write_all(&chunk).await.map_err(|e| e.to_string())?;
        }
        out.flush().await.map_err(|e| e.to_string())?;
        drop(out);
        tokio::fs::rename(&part, dest).await.map_err(|e| e.to_string())
    }
    .await;
    if result.is_err() {
        let _ = tokio::fs::remove_file(&part).await;
    }
    result
}

/// Download to `dest`, following up to 8 redirects. Gives up after `idle` with no data.
pub async fn download_file(url: &str, dest: &Path, headers: &[(String, String)], idle: Duration) -> Result<PathBuf, NetError> {
    reject_if_blocked()?;
    let part = part_path(dest);
    let result = cancellable(download_inner(url, dest, &part, headers, idle)).await;
    if result.is_err() {
        let _ = tokio::fs::remove_file(&part).await;
    }
    result
}

fn part_path(dest: &Path) -> PathBuf {
    let mut name = dest.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    dest.with_file_name(name)
}

async fn download_inner(url: &str, dest: &Path, part: &Path, headers: &[(String, String)], idle: Duration) -> Result<PathBuf, NetError> {
    let mut current = reqwest::Url::parse(url).map_err(transport)?;
    let mut redirects = 0;
    loop {
        if redirects > MAX_REDIRECTS {
            return Err(NetError::TooManyRedirects);
        }
        reject_if_blocked()?;
        let mut deadline = Instant::now() + idle;
        let req = build_get(current.as_str(), &[("User-Agent", USER_AGENT)], headers);
        let mut res = match timeout_at(deadline, req.send()).await {
            Err(_) => return Err(note_failure(NetError::Timeout)),
            Ok(Err(e)) => return Err(note_failure(transport(e))),
            Ok(Ok(r)) => r,
        };
        let status = res.status().as_u16();
        let location = res.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()).map(str::to_string);
        if (300..400).contains(&status) {
            if let Some(loc) = location {
                current = current.join(&loc).map_err(transport)?;
                redirects += 1;
                continue;
            }
        }
        if status >= 400 {
            note_success();
            return Err(NetError::DownloadStatus(status));
        }

        if let Some(dir) = dest.parent() {
            tokio::fs::create_dir_all(dir).await.map_err(|e| note_failure(transport(e)))?;
        }
        let mut out = tokio::fs::File::create(part).await.map_err(|e| note_failure(transport(e)))?;
        loop {
            let chunk = match timeout_at(deadline, res.chunk()).await {
                Err(_) => return Err(note_failure(NetError::Timeout)),
                Ok(Err(e)) => return Err(note_failure(transport(e))),
                Ok(Ok(c)) => c,
            };
            let Some(chunk) = chunk else { break };
            deadline = Instant::now() + idle;
            out.write_all(&chunk).await.map_err(|e| note_failure(transport(e)))?;
        }
        out.flush().await.map_err(|e| note_failure(transport(e)))?;
        drop(out);
        tokio::fs::rename(part, dest).await.map_err(|e| note_failure(transport(e)))?;
        note_success();
        return Ok(dest.to_path_buf());
    }
}
