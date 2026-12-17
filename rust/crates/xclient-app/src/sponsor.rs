//! The sponsor banner on Home. The current ad lives on xrcsm.online as /xclient/sponsor.json
//! (`{id, image, link, title?, text?}`, set with scripts/sponsor.cjs), so it changes without a
//! release. The feed and its image are cached in `<app data>/sponsor/`, so the last ad still
//! shows offline. No feed, a bad feed or a missing image shows nothing.

use crate::shell::Shell;
use crate::home_theme::*;
use crate::ui::rem;
use gpui::{Context, FontWeight, IntoElement, SharedString, div, img, prelude::*};
use serde_json::Value;
use std::path::PathBuf;

const FEED_URL: &str = "https://xrcsm.online/xclient/sponsor.json";
/// How often the feed is checked again while X Client stays open.
const REFRESH: std::time::Duration = std::time::Duration::from_secs(30 * 60);
const MAX_IMAGE: usize = 3 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Sponsor {
    pub id: String,
    pub image: PathBuf,
    pub link: String,
    pub title: String,
    pub text: String,
}

fn feed_url() -> String {
    std::env::var("XCLIENT_SPONSOR_URL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| FEED_URL.into())
}

fn dir() -> PathBuf {
    crate::data::app_data().join("sponsor")
}

fn clean_id(s: &str) -> Option<String> {
    let id: String = s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(64).collect();
    (!id.is_empty()).then_some(id)
}

/// Only web links are opened: nothing in the feed can start a program or open a file.
fn safe_link(s: &str) -> Option<String> {
    let s = s.trim();
    let ok = s.len() <= 500 && !s.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"');
    (ok && !host_of(s).is_empty()).then(|| s.to_string())
}

/// The host of an https address, or "" when it isn't one.
fn host_of(url: &str) -> &str {
    let Some(rest) = url.strip_prefix("https://") else { return "" };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
    let host = host.split(':').next().unwrap_or("");
    if host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') { host } else { "" }
}

fn ext_of(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("jpg"),
        [b'G', b'I', b'F', b'8', ..] => Some("gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        _ => None,
    }
}

/// The ad from a feed, if it is usable. `image` is resolved against the feed's address.
fn parse(feed: &Value, feed_url: &str) -> Option<(String, String, String, String, String)> {
    let id = clean_id(feed.get("id")?.as_str()?)?;
    let image = feed.get("image")?.as_str()?.trim();
    let image = if image.starts_with('/') && !image.starts_with("//") {
        let origin = feed_url.find("://").map(|i| i + 3).and_then(|i| feed_url[i..].find('/').map(|j| &feed_url[..i + j])).unwrap_or(feed_url);
        format!("{origin}{image}")
    } else {
        image.to_string()
    };
    // https only; plain http just for a local test feed
    let local = image.starts_with("http://127.0.0.1") || image.starts_with("http://localhost");
    if host_of(&image).is_empty() && !local {
        return None;
    }
    let link = safe_link(feed.get("link")?.as_str()?)?;
    let s = |k: &str, n: usize| feed.get(k).and_then(Value::as_str).unwrap_or("").trim().chars().take(n).collect::<String>();
    Some((id, image, link, s("title", 60), s("text", 120)))
}

fn cached_image(id: &str) -> Option<PathBuf> {
    ["png", "jpg", "gif", "webp"].iter().map(|e| dir().join(format!("{id}.{e}"))).find(|p| p.is_file())
}

/// The last ad that was shown, from disk.
pub fn load_cached() -> Option<Sponsor> {
    let feed: Value = serde_json::from_slice(&std::fs::read(dir().join("feed.json")).ok()?).ok()?;
    let (id, _, link, title, text) = parse(&feed, &feed_url())?;
    let image = cached_image(&id)?;
    Some(Sponsor { id, image, link, title, text })
}

/// Fetch the feed and its image. `Ok(None)` when there is no ad right now (the cache is cleared).
async fn fetch() -> Result<Option<Sponsor>, String> {
    let url = feed_url();
    let (status, body) = xclient_core::http::get_bytes_following(&url, &[]).await?;
    if status == 404 || status == 204 {
        let _ = std::fs::remove_dir_all(dir());
        return Ok(None);
    }
    if status >= 400 {
        return Err(format!("sponsor feed: {status}"));
    }
    let feed: Value = serde_json::from_slice(&body).map_err(|e| format!("sponsor feed: {e}"))?;
    let Some((id, image_url, link, title, text)) = parse(&feed, &url) else {
        let _ = std::fs::remove_dir_all(dir());
        return Ok(None);
    };
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    let image = match cached_image(&id) {
        Some(p) => p,
        None => {
            let (status, bytes) = xclient_core::http::get_bytes_following(&image_url, &[]).await?;
            if status >= 400 || bytes.len() > MAX_IMAGE {
                return Err(format!("sponsor image: {status}, {} bytes", bytes.len()));
            }
            let ext = ext_of(&bytes).ok_or("sponsor image: not a png, jpg, gif or webp")?;
            // drop older ads' images
            if let Ok(rd) = std::fs::read_dir(dir()) {
                for e in rd.flatten() {
                    if e.file_name() != "feed.json" {
                        let _ = std::fs::remove_file(e.path());
                    }
                }
            }
            let p = dir().join(format!("{id}.{ext}"));
            std::fs::write(&p, &bytes).map_err(|e| e.to_string())?;
            p
        }
    };
    let _ = std::fs::write(dir().join("feed.json"), &body);
    Ok(Some(Sponsor { id, image, link, title, text }))
}

impl Shell {
    /// Show the cached ad now, then keep it in step with the feed.
    pub fn start_sponsor(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                let task = xclient_core::http::runtime().spawn(fetch());
                match task.await {
                    Ok(Ok(s)) => {
                        let ok = this
                            .update(cx, |this, cx| {
                                if this.sponsor != s {
                                    this.sponsor = s;
                                    cx.notify();
                                }
                            })
                            .is_ok();
                        if !ok {
                            return;
                        }
                    }
                    // offline or a bad feed: keep what is shown
                    Ok(Err(e)) => xclient_core::game_log::log(&format!("sponsor: {e}"), "info"),
                    Err(_) => {}
                }
                cx.background_executor().timer(REFRESH).await;
            }
        })
        .detach();
    }
}

/// The banner card: the image, then the title and line under it. The whole card opens the link.
pub fn banner(s: &Sponsor, cx: &mut Context<Shell>) -> gpui::AnyElement {
    let link = s.link.clone();
    let host: SharedString = host_of(&s.link).trim_start_matches("www.").to_string().into();
    div()
        .id(SharedString::from(format!("sponsor-{}", s.id)))
        .debug_selector(|| "sponsor-banner".into())
        .flex_none()
        .flex()
        .flex_col()
        .rounded(px(R_XL))
        .overflow_hidden()
        .border_1()
        .border_color(line())
        .bg(bg_panel())
        .cursor_pointer()
        .hover(|st| st.border_color(line_strong()))
        .child(
            div()
                .relative()
                .w_full()
                .h(px(104.))
                .bg(bg_deep())
                .child(img(s.image.clone()).size_full().object_fit(gpui::ObjectFit::Cover))
                .child(
                    div()
                        .absolute()
                        .top(px(7.))
                        .left(px(7.))
                        .px(px(6.))
                        .py(px(1.))
                        .rounded(px(4.))
                        .bg(gpui::rgba(0x000000a0))
                        .text_size(rem(0.66))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui::rgb(0xffffff))
                        .child("Sponsored"),
                ),
        )
        .when(!s.title.is_empty() || !s.text.is_empty(), |d| {
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .px(px(12.))
                    .py(px(9.))
                    .when(!s.title.is_empty(), |d| d.child(div().truncate().text_size(rem(0.86)).font_weight(FontWeight::SEMIBOLD).text_color(text()).child(s.title.clone())))
                    .when(!s.text.is_empty(), |d| d.child(div().text_size(rem(0.76)).line_height(gpui::relative(1.4)).text_color(text_dim()).child(s.text.clone()))),
            )
        })
        .tooltip(move |_, cx| cx.new(|_| crate::ui::Tip(format!("Opens {host}").into())).into())
        .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&link)))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn feed_parsing() {
        let f = json!({"id": "craft-smp 1", "image": "/xclient/sponsor/a.png", "link": "https://example.com/join", "title": "Join", "text": "Hi"});
        let (id, image, link, title, text) = parse(&f, FEED_URL).unwrap();
        assert_eq!(id, "craft-smp1");
        assert_eq!(image, "https://xrcsm.online/xclient/sponsor/a.png");
        assert_eq!(link, "https://example.com/join");
        assert_eq!((title.as_str(), text.as_str()), ("Join", "Hi"));
        // only https links, never files or programs
        for bad in ["file:///C:/Windows/system32/calc.exe", "http://example.com", "javascript:alert(1)", "C:\\x.exe"] {
            assert!(parse(&json!({"id": "a", "image": "a.png", "link": bad}), FEED_URL).is_none(), "{bad}");
        }
        assert_eq!(host_of("https://www.Play-x.net:443/a?b"), "www.Play-x.net");
        assert!(parse(&json!({"id": "a", "image": "http://evil.example/a.png", "link": "https://a.com"}), FEED_URL).is_none());
        assert!(parse(&json!({}), FEED_URL).is_none());
        assert_eq!(ext_of(b"\x89PNG\r\n"), Some("png"));
        assert_eq!(ext_of(b"MZ\x90"), None);
    }
}
