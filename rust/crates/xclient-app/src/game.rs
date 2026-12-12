//! Playing: the real `LaunchDeps` (each launch step is a ported xclient-core module, called as
//! electron/launchGame.cjs calls it) and the real `game_session::Host` (processes, priority,
//! presence, the launcher window), plus what the launch tells the window.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use xclient_core::launch_flow::{BoxFuture, LaunchDeps, Log};
use xclient_core::{
    auth, cape_provider, cape_sync, discs, game_log, game_session as gs, hud_bridge, java_runtime, js, launch_env, library_sync, mclc,
    mod_ops, mod_sanitize, options_vault, perf_mods, performance, proc, servers, shaders, totem, win32,
};

/// Something the launch wants the window to know or do.
#[derive(Debug, Clone)]
pub enum UiEvent {
    Progress(f64, String),
    Log(Value),
    LogCleared,
    GameState(Value),
    Minimize,
    Restore,
}

/// Events waiting for the window (drained by a timer on the GPUI side).
pub type Inbox = Arc<Mutex<Vec<UiEvent>>>;

/// Where `electron/` is: what `__dirname` was for the Node modules (bundled jars, images,
/// cape key). `XCLIENT_ELECTRON_DIR`, a folder next to the exe, or the repo in a dev build.
pub fn electron_dir() -> String {
    if let Some(d) = std::env::var_os("XCLIENT_ELECTRON_DIR") {
        return PathBuf::from(d).to_string_lossy().into_owned();
    }
    let mut tries: Vec<PathBuf> = vec![];
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        tries.push(dir.join("electron"));
        tries.push(dir.join("resources").join("electron"));
    }
    tries.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("..").join("electron"));
    let found = tries.into_iter().find(|d| d.join("assets").is_dir()).unwrap_or_default();
    js::resolve(&found.to_string_lossy())
}

/// ffmpeg-static's ffmpeg.exe in a dev checkout, when there.
pub(crate) fn bundled_ffmpeg() -> Option<String> {
    if let Some(p) = std::env::var_os("XCLIENT_FFMPEG").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(js::resolve(&p.to_string_lossy()));
    }
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\..\node_modules\ffmpeg-static\ffmpeg.exe");
    p.is_file().then(|| js::resolve(&p.to_string_lossy()))
}

const CANCELLED: &str = "Launch cancelled";

/// Run a future that isn't Send (the core's steps take `&mut dyn FnMut` loggers) on a blocking
/// thread of the current runtime, as a Send future.
pub(crate) fn off_thread<F, Fut, T>(make: F, failed: impl FnOnce(String) -> T + Send + 'static) -> BoxFuture<T>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: std::future::Future<Output = T>,
    T: Send + 'static,
{
    Box::pin(async move {
        let rt = tokio::runtime::Handle::current();
        match tokio::task::spawn_blocking(move || rt.block_on(make())).await {
            Ok(v) => v,
            Err(e) => failed(e.to_string()),
        }
    })
}

fn cape_err(e: cape_provider::CapeError) -> String {
    match e {
        cape_provider::CapeError::Cancelled => CANCELLED.into(),
        cape_provider::CapeError::Fs(m) => m,
    }
}

fn perf_err(e: perf_mods::PerfError) -> String {
    match e {
        perf_mods::PerfError::Cancelled => CANCELLED.into(),
        perf_mods::PerfError::Fs(m) => m,
    }
}

fn shader_err(e: shaders::LoaderError) -> String {
    match e {
        shaders::LoaderError::Cancelled => CANCELLED.into(),
        shaders::LoaderError::Fs(m) => m,
    }
}

pub struct RealDeps {
    pub app_data: String,
    pub electron: String,
}

impl RealDeps {
    fn totem_paths(&self) -> totem::Paths {
        totem::Paths { app_data: self.app_data.clone(), electron_dir: self.electron.clone(), bundled_ffmpeg: bundled_ffmpeg() }
    }
    fn disc_paths(&self) -> discs::Paths {
        discs::Paths {
            app_data: self.app_data.clone(),
            home: std::env::var("USERPROFILE").unwrap_or_default(),
            bundled_ffmpeg: bundled_ffmpeg(),
            resources_dir: String::new(),
            temp_dir: std::env::temp_dir().to_string_lossy().into_owned(),
        }
    }
    fn perf(&self) -> serde_json::Map<String, Value> {
        performance::load_settings(&self.app_data)
    }
}

impl LaunchDeps for RealDeps {
    fn restore_options(&self, game_dir: &str) -> Vec<String> {
        let mut logs = vec![];
        options_vault::restore_options(Path::new(game_dir), &mut logs);
        logs
    }
    fn perf_flags(&self) -> (bool, bool, bool) {
        let s = self.perf();
        let on = s.get("enabled") != Some(&json!(false));
        let mods = on && s.get("installPerfMods") != Some(&json!(false));
        (on, mods, performance::status(&s).get("applyVideoSettings") == Some(&json!(true)))
    }
    fn boosted_max_memory(&self, chosen: &str) -> String {
        performance::boosted_max_memory(Some(&json!(chosen)), win32::memory().0)
    }
    fn boosted_min_memory(&self, max: &str, _min: &str) -> String {
        performance::boosted_min_memory(Some(&json!(max)))
    }
    fn apply_pending_mod_ops(&self, game_dir: &str) -> Vec<String> {
        mod_ops::apply_pending_mod_ops(Path::new(game_dir)).2
    }
    fn sync_library(&self, game_dir: &str, library: &Value, mc: &str, loader: &str, log: Log) -> BoxFuture<Result<Value, library_sync::SyncError>> {
        let (app, dir, lib, mc, loader) = (self.app_data.clone(), game_dir.to_string(), library.clone(), json!(mc), json!(loader));
        // The sync's future isn't Send: run it on a blocking thread of the same runtime.
        Box::pin(async move {
            let rt = tokio::runtime::Handle::current();
            tokio::task::spawn_blocking(move || {
                rt.block_on(async {
                    let l = move |s: String| log(s);
                    library_sync::sync_library_files(&app, &dir, &lib, Some(&mc), Some(&loader), &l, &gs::is_launch_cancelled).await
                })
            })
            .await
            .unwrap_or_else(|e| Err(library_sync::SyncError::Other(e.to_string())))
        })
    }
    fn get_launch_auth(&self, account_id: Option<Value>) -> BoxFuture<Value> {
        let app = self.app_data.clone();
        Box::pin(async move { auth::get_launch_auth(&app, account_id.as_ref()).await })
    }
    fn ensure_cape_provider(&self, game_dir: &str, mc: &str, log: Log) -> BoxFuture<Result<(), String>> {
        let (app, dir, mc) = (self.app_data.clone(), game_dir.to_string(), json!(mc));
        off_thread(
            move || async move {
                let mut l = move |s: String| log(s);
                cape_provider::ensure_cape_provider(&app, &dir, Some(&mc), &mut l).await.map(|_| ()).map_err(cape_err)
            },
            Err,
        )
    }
    fn republish_active_cape(&self, uuid: &str, game_dir: &str, player: Option<Value>) -> BoxFuture<Result<Value, String>> {
        let (app, uuid, dir) = (self.app_data.clone(), json!(uuid), json!(game_dir));
        Box::pin(async move {
            let a1 = app.clone();
            let a2 = app.clone();
            cape_sync::republish_active_cape(&app, Some(&uuid), Some(&dir), player.as_ref(), async move || Ok(auth::get_launch_auth(&a1, None).await), move || {
                Ok(auth::get_account_info(&a2))
            })
            .await
        })
    }
    fn ensure_totem_pack(&self, game_dir: &str) -> Result<Value, String> {
        totem::ensure_totem_pack(&self.totem_paths(), game_dir)
    }
    fn ensure_disc_pack(&self, game_dir: &str) -> BoxFuture<Result<Value, String>> {
        let (p, dir) = (self.disc_paths(), game_dir.to_string());
        Box::pin(async move { discs::ensure_disc_pack(&p, &dir).await })
    }
    fn ensure_hud_bridge_mods(&self, game_dir: &str, mc: &str, loader: &str, log: Log) -> Result<Value, String> {
        let mut l = move |s: String| log(s);
        hud_bridge::ensure_hud_bridge_mods(&self.electron, &self.app_data, game_dir, Some(&json!(mc)), Some(&json!(loader)), &mut l)
    }
    fn set_launch_context(&self, _mc: &str, _loader: &str, _fabric_hud: bool) {
        // The in-game mod menu isn't in the native app yet.
    }
    fn sanitize_mods(&self, mods_dir: &str, mc: &str, log: Log) -> Result<(u32, u32), String> {
        let mut l = move |s: String| log(s);
        Ok(mod_sanitize::sanitize_mods_for_version(mods_dir, mc, mc, &mut l))
    }
    fn sync_performance_mods(&self, game_dir: &str, mc: &str, loader: &str, _wanted: &Value, enabled: bool, log: Log) -> BoxFuture<Result<Value, String>> {
        let (app, dir, mc, loader) = (self.app_data.clone(), game_dir.to_string(), json!(mc), json!(loader));
        off_thread(
            move || async move {
                let mut l = move |s: String| log(s);
                perf_mods::sync_performance_mods(&app, &dir, perf_mods::SyncOpts { mc_version: Some(&mc), loader: Some(&loader), enabled }, &mut l).await.map_err(perf_err)
            },
            Err,
        )
    }
    fn ensure_shader_loader(&self, game_dir: &str, mc: &str, loader: &str, log: Log) -> BoxFuture<Result<Value, String>> {
        let (dir, mc, loader) = (game_dir.to_string(), json!(mc), json!(loader));
        off_thread(
            move || async move {
                let mut l = move |s: String| log(s);
                shaders::ensure_shader_loader(&dir, Some(&mc), Some(&loader), false, &mut l).await.map_err(shader_err)
            },
            Err,
        )
    }
    fn ensure_fabric_api(&self, game_dir: &str, mc: &str, loader: &str, log: Log) -> BoxFuture<Result<Value, String>> {
        let (app, dir, mc, loader) = (self.app_data.clone(), game_dir.to_string(), json!(mc), json!(loader));
        off_thread(
            move || async move {
                let mut l = move |s: String| log(s);
                perf_mods::ensure_fabric_api_for_version(&app, &dir, Some(&mc), Some(&loader), &mut l).await.map_err(perf_err)
            },
            Err,
        )
    }
    fn required_java_major(&self, mc: &str) -> i64 {
        java_runtime::required_java_major(mc)
    }
    fn ensure_temurin25(&self, log: Log) -> BoxFuture<()> {
        let app = self.app_data.clone();
        Box::pin(async move {
            let l = move |s: String| log(s);
            java_runtime::ensure_temurin25(&app, &l, &|_| {}).await;
        })
    }
    fn java_requirement(&self, mc: &str) -> Value {
        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
        let find = |major: i64| json!(launch_env::find_java(major as u32));
        java_runtime::get_java_requirement(&self.app_data, Some(&json!(mc)), &pf, Some(&find)).unwrap_or(json!({}))
    }
    fn find_java(&self, major: i64) -> Option<String> {
        launch_env::find_java(major as u32)
    }
    fn java_major_version(&self, path: &str) -> u32 {
        launch_env::java_major_version(path)
    }
    fn ensure_fabric_profile(&self, game_dir: &str, mc: &str) -> BoxFuture<Result<Value, String>> {
        let (dir, mc) = (game_dir.to_string(), mc.to_string());
        Box::pin(async move { launch_env::ensure_fabric_profile(&dir, &mc).await })
    }
    fn normalize_address(&self, address: Option<&Value>) -> Option<String> {
        servers::normalize_address(address)
    }
    fn ensure_server_listed(&self, address: &str, name: &Value) -> BoxFuture<Result<(), String>> {
        let (app, addr, name) = (self.app_data.clone(), json!(address), name.clone());
        Box::pin(async move { servers::ensure_server_listed(&app, Some(&addr), Some(&name)).await })
    }
    fn save_last_server(&self, address: &str) {
        servers::save_last_server(&self.app_data, Some(&json!(address)));
    }
    fn set_connected_server(&self, _address: Option<&str>) {
        // The in-game mod menu isn't in the native app yet.
    }
    fn quick_play_for_version(&self, mc: &str, address: &str) -> Option<Value> {
        servers::quick_play_for_version(Some(&json!(mc)), Some(&json!(address)))
    }
    fn merge_jvm_args(&self, args: &[String], enabled: bool, _java_major: u32) -> Vec<Value> {
        performance::merge_jvm_args(Some(&json!(args)), enabled)
    }
    fn boost_env(&self, env: &Value, _enabled: bool) -> Value {
        performance::boost_env(Some(env))
    }
    fn apply_video_options(&self, game_dir: &str) -> Result<(), String> {
        performance::apply_video_options(game_dir, true, true).map(|_| ())
    }
    fn apply_camera_stutter_fixes(&self, game_dir: &str) -> Result<Value, String> {
        performance::apply_camera_stutter_fixes(game_dir)
    }
    fn launch(&self, opts: Value, on_debug: Log, on_close: Arc<dyn Fn(Option<i64>) + Send + Sync>) -> BoxFuture<Result<Option<u32>, String>> {
        Box::pin(async move {
            let emit: mclc::Emit = Arc::new(move |event: &str, v: Value| match event {
                "debug" => {
                    if let Some(s) = v.as_str() {
                        on_debug(s.to_string());
                    }
                }
                "close" => on_close(v.as_i64()),
                _ => {}
            });
            Ok(mclc::launch(&opts, emit).await)
        })
    }
    fn find_official_launcher(&self) -> Option<String> {
        launch_env::find_official_minecraft_launcher()
    }
    fn spawn_official_launcher(&self, path: &str, game_dir: &str) -> Option<u32> {
        let mut c = Command::new(path);
        c.args(["--workDir", game_dir]).current_dir(js::dirname(path)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        c.spawn().ok().map(|child| child.id())
    }
    fn free_memory(&self) -> f64 {
        win32::memory().1
    }
    fn kill(&self, pid: u32) {
        let mut c = Command::new("taskkill");
        c.args(["/PID", &pid.to_string(), "/F"]).stdout(Stdio::null()).stderr(Stdio::null());
        proc::hide_window(&mut c);
        let _ = c.spawn();
    }
}

/// launchGame.cjs findMinecraftJavaPid's PowerShell, unchanged.
fn java_pid_script(game_dir: &str, launcher_pid: Option<u32>) -> String {
    let needle = game_dir.replace('\\', "\\\\").replace('\'', "''").to_lowercase();
    format!(
        r#"
$ErrorActionPreference = 'SilentlyContinue'
$launcher = {root}
$needle = '{needle}'
$procs = @(Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,Name,CommandLine)
$tree = New-Object 'System.Collections.Generic.HashSet[int]'
if ($launcher -gt 0) {{
  [void]$tree.Add($launcher)
  $changed = $true
  while ($changed) {{
    $changed = $false
    foreach ($p in $procs) {{
      $ppid = [int]$p.ParentProcessId
      $procId = [int]$p.ProcessId
      if ($tree.Contains($ppid) -and -not $tree.Contains($procId)) {{
        [void]$tree.Add($procId)
        $changed = $true
      }}
    }}
  }}
}}
$best = 0
$bestScore = -1
foreach ($p in $procs) {{
  $name = [string]$p.Name
  if ($name -notmatch '^(javaw|java)\.exe$') {{ continue }}
  $procId = [int]$p.ProcessId
  $cmd = ([string]$p.CommandLine).ToLowerInvariant()
  $score = 0
  if ($tree.Contains($procId)) {{ $score += 100 }}
  if ($needle -and $cmd.Contains($needle)) {{ $score += 50 }}
  if ($cmd -match 'net\.minecraft|fabricmc|quiltmc|minecraftforge|legacyjavafixer') {{ $score += 20 }}
  if ($name -ieq 'javaw.exe') {{ $score += 1 }}
  if ($score -lt 20) {{ continue }}
  if ($score -gt $bestScore) {{
    $bestScore = $score
    $best = $procId
  }}
}}
if ($best -gt 0) {{ Write-Output $best }}
"#,
        root = launcher_pid.unwrap_or(0)
    )
}

/// launchGame.cjs findGamePids's PowerShell, unchanged.
fn game_pids_script(game_dir: &str) -> String {
    let needle = game_dir.replace('\'', "''").to_lowercase();
    format!(
        "$n = '{needle}'\nGet-CimInstance Win32_Process -Filter \"Name='javaw.exe' or Name='java.exe'\" -Property ProcessId,CommandLine |\n  Where-Object {{ $c = ([string]$_.CommandLine).ToLowerInvariant(); $c.Contains(\"--gamedir\") -and $c.Contains($n) }} |\n  ForEach-Object {{ $_.ProcessId }}"
    )
}

/// The least-busy logical core in lines of "<index or 'socket,core'> <percent>".
pub(crate) fn quietest_core(sample: &str) -> Option<u32> {
    let mut best: Option<(f64, u32)> = None;
    for l in sample.lines() {
        let mut it = l.split_whitespace();
        let (Some(name), Some(v)) = (it.next(), it.next()) else { continue };
        let (Ok(idx), Ok(busy)) = (name.rsplit(',').next().unwrap_or(name).parse::<u32>(), v.parse::<f64>()) else { continue };
        if best.is_none_or(|(b, _)| busy < b) {
            best = Some((busy, idx));
        }
    }
    best.map(|(_, i)| i)
}

async fn powershell(script: String) -> Option<String> {
    tokio::task::spawn_blocking(move || {
        let args: Vec<String> = ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command"].iter().map(|s| s.to_string()).chain([script]).collect();
        let out = proc::run("powershell.exe", &args, Duration::from_secs(8));
        out.ok.then_some(out.stdout)
    })
    .await
    .ok()
    .flatten()
}

pub struct GameHost {
    pub app_data: String,
    pub electron: String,
    pub inbox: Inbox,
}

impl GameHost {
    fn post(&self, e: UiEvent) {
        self.inbox.lock().unwrap().push(e);
    }
}

impl gs::Host for GameHost {
    fn is_alive(&self, pid: u32) -> bool {
        win32::is_alive(pid)
    }
    fn kill_tree(&self, pid: u32) -> Result<(), String> {
        let mut c = Command::new("taskkill");
        c.args(["/PID", &pid.to_string(), "/T", "/F"]).stdout(Stdio::null()).stderr(Stdio::null());
        proc::hide_window(&mut c);
        c.spawn().map(|_| ()).map_err(|e| e.to_string())
    }
    fn find_java_pid(&self, game_dir: &str, launcher_pid: Option<u32>) -> gs::BoxFuture<Option<u32>> {
        let script = java_pid_script(game_dir, launcher_pid);
        Box::pin(async move {
            let out = powershell(script).await?;
            let last = out.trim().lines().last().unwrap_or("").trim().to_string();
            last.parse::<u32>().ok().filter(|p| *p > 0)
        })
    }
    fn find_game_pids(&self, game_dir: &str) -> gs::BoxFuture<Vec<u32>> {
        let script = game_pids_script(game_dir);
        Box::pin(async move { powershell(script).await.map(|o| o.split_whitespace().filter_map(|n| n.parse::<u32>().ok()).filter(|n| *n > 0).collect()).unwrap_or_default() })
    }
    fn run_hook(&self, command: &str) -> Result<(), String> {
        let mut c = Command::new("cmd.exe");
        c.args(["/d", "/s", "/c", command]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        proc::hide_window(&mut c);
        c.spawn().map(|_| ()).map_err(|e| e.to_string())
    }
    fn boost_game_priority(&self, pid: u32) -> Option<String> {
        let s = performance::load_settings(&self.app_data);
        if pid == 0 || s.get("enabled") == Some(&json!(false)) {
            return None;
        }
        if s.get("highPriority") == Some(&json!(false)) {
            return win32::set_priority(pid, win32::Priority::AboveNormal).then(|| "above normal".into());
        }
        if win32::set_priority(pid, win32::Priority::High) {
            return Some("high".into());
        }
        win32::set_priority(pid, win32::Priority::AboveNormal).then(|| "above normal".into())
    }
    fn pin_launcher_to_quiet_cores(&self) -> gs::BoxFuture<Option<Vec<u32>>> {
        // performance.cjs pinLauncherToQuietCores: the least-busy core, lowest priority, until the game closes
        let s = performance::load_settings(&self.app_data);
        let off = s.get("enabled") == Some(&json!(false)) || s.get("pinLauncher") == Some(&json!(false));
        Box::pin(async move {
            let count = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0);
            if off || count < 4 {
                return None;
            }
            let sample = powershell(r#"(Get-Counter '\Processor(*)\% Processor Time' -SampleInterval 1 -MaxSamples 1).CounterSamples | Where-Object { $_.InstanceName -ne '_total' } | ForEach-Object { "$($_.InstanceName) $($_.CookedValue)" }"#.into()).await?;
            let core = quietest_core(&sample)?;
            let mask: u64 = 1u64 << core.min(62);
            let pid = std::process::id();
            powershell(format!("$p = Get-Process -Id {pid}; $p.ProcessorAffinity = [IntPtr]{mask}; $p.PriorityClass = 'Idle'")).await?;
            Some(vec![core])
        })
    }
    fn idle_launcher_priority(&self) {}
    fn minimize_launcher_if_boosted(&self) -> Result<bool, String> {
        let s = performance::load_settings(&self.app_data);
        let on = s.get("enabled") != Some(&json!(false)) && s.get("minimizeLauncher") != Some(&json!(false));
        if on {
            self.post(UiEvent::Minimize);
        }
        Ok(on)
    }
    fn keep_launcher_open(&self) {
        self.post(UiEvent::Restore);
    }
    fn restore_launcher(&self) {
        self.post(UiEvent::Restore);
    }
    fn unpin_launcher(&self) {
        let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(63);
        let mask: u64 = (1u64 << n) - 1;
        let pid = std::process::id();
        let script = format!("$p = Get-Process -Id {pid}; $p.ProcessorAffinity = [IntPtr]{mask}; $p.PriorityClass = 'Normal'");
        std::thread::spawn(move || {
            let args: Vec<String> = ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command"].iter().map(|s| s.to_string()).chain([script]).collect();
            let _ = proc::run("powershell.exe", &args, Duration::from_secs(8));
        });
    }
    fn presence_start(&self, uuid: &str) {
        let log: cape_sync::LogFn = Arc::new(|line: &str, level: &str| game_log::log(line, level));
        cape_sync::start_presence_heartbeat(&self.app_data, Some(&json!(uuid)), vec![PathBuf::from(&self.electron)], Some(log));
    }
    fn presence_stop(&self, uuid: &str) {
        cape_sync::stop_presence_heartbeat(Some((&self.app_data, &json!(uuid), vec![PathBuf::from(&self.electron)])));
    }
    fn mod_menu_started(&self) {}
    fn mod_menu_closed(&self) {}
    fn discord_in_game(&self, _in_game: bool) {}
    fn send(&self, channel: &str, payload: Value) {
        if channel == "game-state" {
            self.post(UiEvent::GameState(payload));
        }
    }
}

/// Wire the core to this window: game_session's host and the launch's log / progress.
pub fn install(app_data: &str, inbox: Inbox) {
    let electron = electron_dir();
    gs::set_host(Arc::new(GameHost { app_data: app_data.into(), electron, inbox: inbox.clone() }));
    let b: game_log::Broadcast = Arc::new(move |channel: &str, payload: Value| {
        let e = match channel {
            "launch-progress" => UiEvent::Progress(js::to_number(payload.get("percent")), js::or_empty(payload.get("message"))),
            "game-log" => UiEvent::Log(payload),
            "game-log-clear" => UiEvent::LogCleared,
            _ => return,
        };
        inbox.lock().unwrap().push(e);
    });
    game_log::set_broadcast(Some(b));
    let hooks = Arc::new(CommandHooks { app_data: app_data.into() });
    match xclient_core::game_commands::register(app_data, Arc::new(CommandLauncher), hooks) {
        Ok(()) => crate::applog::info("game commands: listening for in-game restart"),
        Err(e) => crate::applog::warn(&format!("game commands: could not listen: {e}")),
    }
}

/// The last main-game launch, so "Restart Minecraft" in the game can repeat it.
static LAST_LAUNCH: Mutex<Option<Value>> = Mutex::new(None);

/// What to launch again on an in-game restart: the last launch from this window, or, when
/// X Client was reopened while the game kept running, the active profile and account now.
fn last_launch(app_data: &str) -> Value {
    if let Some(p) = LAST_LAUNCH.lock().unwrap().clone() {
        return p;
    }
    let state = xclient_core::launcher_store::load_launcher_state(Path::new(app_data)).unwrap_or(Value::Null);
    play_payload(&state, None)
}

/// The in-game "Restart" / "Restart and rejoin" buttons (game-command.json) see the game
/// through game_session.
struct CommandLauncher;

impl xclient_core::game_commands::Launcher for CommandLauncher {
    fn is_game_running(&self) -> bool {
        gs::is_game_running()
    }
    fn close_game(&self) {
        let _ = gs::close_game();
    }
    fn is_process_alive(&self, pid: &Value) -> bool {
        pid.as_f64().is_some_and(|p| p > 0.0 && win32::is_alive(p as u32))
    }
    fn get_second_game(&self, pid: &Value) -> Option<Value> {
        let pid = pid.as_f64().filter(|p| *p > 0.0)? as u32;
        gs::get_second_game(pid).map(|g| json!({ "name": g.name, "payload": g.payload }))
    }
    fn list_second_games(&self) {
        let _ = gs::list_second_games();
    }
}

/// ...and launch it again the way Play does.
struct CommandHooks {
    app_data: String,
}

impl xclient_core::game_commands::Hooks for CommandHooks {
    fn get_last_launch(&self) -> Value {
        last_launch(&self.app_data)
    }
    fn relaunch(&self, payload: Value) -> xclient_core::game_commands::BoxFuture {
        let app = self.app_data.clone();
        Box::pin(async move {
            let deps = Arc::new(RealDeps { app_data: app.clone(), electron: electron_dir() });
            Ok(launch_minecraft(app, payload, deps).await)
        })
    }
    fn relaunch_second(&self, payload: Value) -> xclient_core::game_commands::BoxFuture {
        // launch_minecraft picks main or second game by account, as relaunchSecond does.
        self.relaunch(payload)
    }
    fn log(&self, line: &str, level: &str) {
        game_log::log(line, level);
    }
}

/// The Play button's payload, as src/App.tsx runLaunch builds it from the profile.
pub fn play_payload(state: &Value, account_id: Option<&str>) -> Value {
    let profiles = state.get("profiles").and_then(Value::as_array).cloned().unwrap_or_default();
    let active = js::or_empty(state.get("activeProfileId"));
    let profile = profiles.iter().find(|p| js::or_empty(p.get("id")) == active).or(profiles.first()).cloned().unwrap_or(json!({}));
    let ids = |k: &str| -> Vec<String> { profile.get(k).and_then(Value::as_array).map(|a| a.iter().map(|v| js::or_empty(Some(v))).collect()).unwrap_or_default() };
    let (owned, enabled) = (ids("ownedIds"), ids("enabledIds"));
    let library: Vec<Value> = state
        .get("library")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|i| {
            let id = js::or_empty(i.get("id"));
            let is_owned = owned.contains(&id);
            let mut row = serde_json::Map::new();
            for k in ["id", "kind", "filePath", "fileName"] {
                if let Some(v) = i.get(k) {
                    row.insert(k.into(), v.clone());
                }
            }
            row.insert("enabled".into(), json!(is_owned && enabled.contains(&id)));
            row.insert("owned".into(), json!(is_owned));
            for k in ["source", "title", "loader", "version"] {
                if let Some(v) = i.get(k) {
                    row.insert(k.into(), v.clone());
                }
            }
            Value::Object(row)
        })
        .collect();
    let has_mods = library.iter().any(|i| i["enabled"] == json!(true) && i["kind"] != json!("resourcepack") && i["kind"] != json!("modpack"));
    let loader = js::or_empty(profile.get("loader"));
    let loader = if loader == "vanilla" && has_mods { "fabric".to_string() } else { loader };
    let gb = profile.get("memoryMaxGb").and_then(Value::as_f64).unwrap_or(4.0);
    let min = (gb / 2.0).floor().clamp(1.0, 2.0);
    let mut p = serde_json::Map::new();
    p.insert("profileId".into(), profile.get("id").cloned().unwrap_or(Value::Null));
    if let Some(a) = account_id {
        p.insert("accountId".into(), json!(a));
    }
    p.insert("mcVersion".into(), profile.get("mcVersion").cloned().unwrap_or(Value::Null));
    p.insert("loader".into(), json!(loader));
    p.insert("memoryMax".into(), json!(format!("{}G", js::number_to_string(gb))));
    p.insert("memoryMin".into(), json!(format!("{}G", js::number_to_string(min))));
    for k in ["javaArgs", "envVars", "preLaunchHook", "wrapperCommand", "postExitHook"] {
        if let Some(v) = profile.get(k) {
            p.insert(k.into(), v.clone());
        }
    }
    p.insert("library".into(), Value::Array(library));
    Value::Object(p)
}

/// main.cjs `launch-minecraft`: each account gets its own game (an open one is never closed to
/// start another), then launchMain normalizes the payload and runs the launch.
pub async fn launch_minecraft(app_data: String, payload: Value, deps: Arc<RealDeps>) -> Value {
    let account = match payload.get("accountId").filter(|v| js::truthy(Some(v))) {
        Some(v) => js::to_string(v),
        None => js::or_empty(auth::get_account_info(&app_data).get("profile").and_then(|p| p.get("uuid"))),
    };
    let mut payload = payload;
    payload["accountId"] = json!(account);
    match gs::route_launch(Some(&json!(account))) {
        "running" => return json!({ "ok": false, "running": true, "secondInstance": true, "message": "That account is already playing." }),
        "second" => return xclient_core::launch_flow::launch_second_instance(&app_data, &payload, deps.clone()).await,
        _ => {}
    }
    *LAST_LAUNCH.lock().unwrap() = Some(payload.clone());
    let normalized = match library_sync::normalize_launch_payload(&app_data, &payload) {
        Ok(v) => v,
        Err(e) => return json!({ "ok": false, "running": false, "message": e }),
    };
    match xclient_core::launch_flow::launch_x_client_game(&app_data, &normalized, deps).await {
        Ok(v) => v,
        Err(e) => json!({ "ok": false, "running": false, "message": e }),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn picks_the_quietest_core() {
        assert_eq!(super::quietest_core("0 35.5
1 2.25
2 9
_total 15"), Some(1));
        assert_eq!(super::quietest_core("0,3 50
0,4 1"), Some(4));
        assert_eq!(super::quietest_core(""), None);
    }

    use super::*;

    #[test]
    fn payload_like_react() {
        let state = json!({
            "library": [
                { "id": "m1", "kind": "mod", "fileName": "a.jar", "title": "A" },
                { "id": "m2", "kind": "mod", "fileName": "b.jar" },
                { "id": "r1", "kind": "resourcepack", "fileName": "r.zip" }
            ],
            "profiles": [{ "id": "p", "name": "P", "mcVersion": "1.21.4", "loader": "vanilla", "memoryMaxGb": 6, "javaArgs": "-Xss2M",
                "ownedIds": ["m1", "m2", "r1"], "enabledIds": ["m1", "r1"] }],
            "activeProfileId": "p",
        });
        let p = play_payload(&state, Some("uuid1"));
        assert_eq!(p["loader"], "fabric", "vanilla with mods launches Fabric");
        assert_eq!(p["memoryMax"], "6G");
        assert_eq!(p["memoryMin"], "2G");
        assert_eq!(p["accountId"], "uuid1");
        assert_eq!(p["javaArgs"], "-Xss2M");
        let lib = p["library"].as_array().unwrap();
        assert_eq!(lib[0]["enabled"], true);
        assert_eq!(lib[1]["enabled"], false);
        assert_eq!(lib[1]["owned"], true);
        assert!(electron_dir().ends_with("electron"), "{}", electron_dir());
    }

    /// The real launch path on an empty temp folder with nobody signed in: it gets as far as
    /// sign-in, asks for it, and the window hears about it on the way.
    #[test]
    fn launch_without_account_asks_to_sign_in() {
        let dir = std::env::temp_dir().join(format!("xclient-app-launch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".xclient")).unwrap();
        let app = dir.to_string_lossy().into_owned();
        let inbox: Inbox = Default::default();
        install(&app, inbox.clone());
        let state = json!({ "library": [], "profiles": [{ "id": "p", "name": "P", "mcVersion": "1.21.4", "loader": "fabric", "memoryMaxGb": 4 }], "activeProfileId": "p" });
        let payload = play_payload(&state, None);
        let deps = Arc::new(RealDeps { app_data: app.clone(), electron: electron_dir() });
        let r = xclient_core::http::runtime().block_on(launch_minecraft(app.clone(), payload, deps));
        assert_eq!(r["ok"], false, "{r}");
        assert_eq!(r["needsLogin"], true, "{r}");
        let events = inbox.lock().unwrap().clone();
        assert!(events.iter().any(|e| matches!(e, UiEvent::Progress(..))), "progress reached the window");
        assert!(events.iter().any(|e| matches!(e, UiEvent::Log(_))), "log lines reached the window");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
