//! Port of minecraft-launcher-core 3.18.2 (what launchGame.cjs starts the game with) and X
//! Client's patched `startMinecraft`: check Java, read or fetch the version json (Mojang's
//! manifest, cached in `cache/json`), download the client jar, natives, libraries (custom /
//! Fabric profile first) and assets, build the JVM / classpath / game arguments, and start Java
//! detached with stdout and stderr piped to the game log.
//!
//! Quirks kept on purpose, since launches depend on them: library checksums are never checked
//! (the Node check isn't awaited), a 404 still leaves its body on disk, a custom profile's
//! `arguments` replace the vanilla ones until fewer than 11 remain, the asset index is named after
//! the custom profile, and "Minecraft 26.x" reads as minor version 3 (natives and log4j rules).
//! Events go to `emit(name, payload)`: `debug`, `arguments`, `data`, `close`.

use crate::cape_sync::{exists, mkdir_p, read_text, via, write_file};
use crate::js;
use serde_json::{Map, Value, json};
use sha1::Digest;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

pub type Emit = Arc<dyn Fn(&str, Value) + Send + Sync>;

const META: &str = "https://launchermeta.mojang.com";
const RESOURCE: &str = "https://resources.download.minecraft.net";

static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::limited(10)).timeout(Duration::from_secs(50)).build().expect("http client")
});

fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Object(m) => m.get(k),
        _ => None,
    }
}

fn s(v: Option<&Value>) -> String {
    v.map(js::to_string).unwrap_or_default()
}

fn truthy(v: Option<&Value>) -> bool {
    js::truthy(v)
}

/// A JS error as `${e}` prints it.
struct Fail(String);

type R<T> = Result<T, Fail>;

fn type_error(of: &str, key: &str) -> Fail {
    Fail(format!("TypeError: Cannot read properties of {of} (reading '{key}')"))
}

/// `v[key]` throwing on undefined / null.
fn prop<'a>(v: Option<&'a Value>, key: &str) -> R<Option<&'a Value>> {
    match v {
        None => Err(type_error("undefined", key)),
        Some(Value::Null) => Err(type_error("null", key)),
        Some(x) => Ok(get(x, key)),
    }
}

fn str_prop(v: Option<&Value>, key: &str) -> R<String> {
    match prop(v, key)? {
        Some(Value::String(s)) => Ok(s.clone()),
        None => Err(Fail(format!("TypeError: Cannot read properties of undefined (reading 'split')"))),
        Some(other) => Ok(js::to_string(other)),
    }
}

/// `parseInt(id.split('.')[n])`
fn id_part(id: &str, n: usize) -> f64 {
    id.split('.').nth(n).map_or(f64::NAN, js::parse_int)
}

fn sha1_file(p: &str) -> Option<String> {
    let bytes = std::fs::read(p).ok()?;
    Some(format!("{:x}", sha1::Sha1::digest(&bytes)))
}

struct Launch {
    opts: Map<String, Value>,
    root: String,
    directory: String,
    version: Option<Value>,
    emit: Emit,
    downloaded: bool,
}

impl Launch {
    fn debug(&self, msg: impl Into<String>) {
        (self.emit)("debug", Value::String(msg.into()));
    }

    fn opt(&self, k: &str) -> Option<&Value> {
        self.opts.get(k)
    }

    fn overrides(&self) -> &Value {
        self.opts.get("overrides").unwrap()
    }

    fn ov(&self, k: &str) -> Option<&Value> {
        get(self.overrides(), k).filter(|v| truthy(Some(v)))
    }

    fn url(&self, k: &str) -> String {
        s(get(self.overrides(), "url").and_then(|u| get(u, k)))
    }

    fn version_opt(&self, k: &str) -> Option<&Value> {
        self.opt("version").and_then(|v| get(v, k))
    }

    fn number(&self) -> String {
        js::template(self.version_opt("number"))
    }

    fn custom(&self) -> Option<String> {
        self.version_opt("custom").filter(|v| truthy(Some(v))).map(js::to_string)
    }

    fn version(&self) -> R<&Value> {
        self.version.as_ref().ok_or_else(|| type_error("undefined", "id"))
    }

    fn version_id(&self) -> R<String> {
        str_prop(Some(self.version()?), "id")
    }

    /// `downloadAsync`: the body always lands in the file (a 404 too); a 404 answers false, a
    /// dropped connection is retried once.
    async fn download(&mut self, url: &str, directory: &str, name: &str, retry: bool) -> R<bool> {
        mkdir_p(directory).map_err(|e| Fail(format!("Error: {e}")))?;
        let target = js::path_join(directory, name);
        self.downloaded = true;
        let _ = std::fs::write(&target, b"");
        let res = match CLIENT.get(via(url)).send().await {
            Ok(r) => r,
            Err(_) => {
                self.debug(format!("[MCLC]: Failed to download asset to {target} due to\nError: socket hang up. Retrying... {retry}"));
                if retry {
                    return Box::pin(self.download(url, directory, name, false)).await;
                }
                return Ok(true);
            }
        };
        let status = res.status().as_u16();
        let body = res.bytes().await.map(|b| b.to_vec()).unwrap_or_default();
        let _ = std::fs::write(&target, &body);
        if status == 404 {
            self.debug(format!("[MCLC]: Failed to download {url} due to: File not found..."));
            return Ok(false);
        }
        Ok(true)
    }

    /// The vanilla version json: on disk, else from the manifest (both cached in `cache/json`).
    async fn get_version(&mut self) -> R<()> {
        let path = self.ov("versionJson").map(js::to_string).unwrap_or_else(|| js::path_join(&self.directory, &format!("{}.json", self.number())));
        if exists(&path) {
            let text = std::fs::read(&path).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| Fail(format!("Error: {e}")))?;
            let v = serde_json::from_str(&text).map_err(|_| Fail("SyntaxError: <invalid JSON>".into()))?;
            self.version = Some(v);
            return Ok(());
        }
        let manifest_url = format!("{}/mc/game/version_manifest.json", self.url("meta"));
        let cache = match self.opt("cache").filter(|c| truthy(Some(c))) {
            Some(c) => format!("{}/json", js::to_string(c)),
            None => format!("{}/cache/json", self.root),
        };
        self.downloaded = true;
        // A request error other than "not found" resolves with the error: the version stays unset.
        let Ok(res) = CLIENT.get(via(&manifest_url)).send().await else { return Ok(()) };
        let body = res.bytes().await.map(|b| b.to_vec()).unwrap_or_default();
        if !exists(&cache) {
            let _ = mkdir_p(&cache);
            self.debug("[MCLC]: Cache directory created.");
        }
        if write_file(&js::normalize_path(&format!("{cache}/version_manifest.json")), &body).is_ok() {
            self.debug("[MCLC]: Cached version_manifest.json");
        }
        let parsed: Value = serde_json::from_slice(&body).map_err(|_| Fail("SyntaxError: <invalid JSON>".into()))?;
        let versions: Vec<Value> = match get(&parsed, "versions") {
            Some(Value::Array(a)) => a.clone(),
            Some(Value::Object(m)) => m.values().cloned().collect(),
            _ => vec![],
        };
        let number = self.number();
        let Some(desired) = versions.iter().find(|v| get(v, "id") == Some(&json!(number))) else {
            return Err(Fail(format!("Error: Failed to find version {number} in version_manifest.json")));
        };
        let url = s(get(desired, "url"));
        let res = CLIENT.get(via(&url)).send().await.map_err(|_| Fail("Error: socket hang up".into()))?;
        let body = res.bytes().await.map(|b| b.to_vec()).unwrap_or_default();
        // Node writes this cache file asynchronously: its line comes after "Parsed".
        let cached = write_file(&js::normalize_path(&format!("{cache}/{number}.json")), &body).is_ok();
        self.debug("[MCLC]: Parsed version from version manifest");
        if cached {
            self.debug(format!("[MCLC]: Cached {number}.json"));
        }
        self.version = Some(serde_json::from_slice(&body).map_err(|_| Fail("SyntaxError: <invalid JSON>".into()))?);
        Ok(())
    }

    /// The library is for another OS (`parseRule`).
    fn excluded(lib: &Value) -> bool {
        let Some(Value::Array(rules)) = get(lib, "rules") else { return false };
        if rules.len() > 1 {
            let allow = get(&rules[0], "action") == Some(&json!("allow"));
            let disallow_osx = get(&rules[1], "action") == Some(&json!("disallow")) && get(&rules[1], "os").and_then(|o| get(o, "name")) == Some(&json!("osx"));
            return !(allow && disallow_osx);
        }
        match rules.first() {
            Some(r) if get(r, "action") == Some(&json!("allow")) && truthy(get(r, "os")) => get(get(r, "os").unwrap(), "name") != Some(&json!("windows")),
            _ => false,
        }
    }

    async fn get_natives(&mut self) -> R<String> {
        let id = self.version_id()?;
        let native_dir = js::resolve(&self.ov("natives").map(js::to_string).unwrap_or_else(|| js::path_join(&js::path_join(&self.root, "natives"), &id)));
        if id_part(&id, 1) >= 19.0 {
            return Ok(self.ov("cwd").map(js::to_string).unwrap_or_else(|| self.root.clone()));
        }
        let empty = std::fs::read_dir(&native_dir).map(|mut d| d.next().is_none()).unwrap_or(true);
        if !exists(&native_dir) || empty {
            mkdir_p(&native_dir).map_err(|e| Fail(format!("Error: {e}")))?;
            let libs = get(self.version()?, "libraries").and_then(Value::as_array).cloned().unwrap_or_default();
            let mut natives = vec![];
            for lib in &libs {
                let Some(cls) = get(lib, "downloads").and_then(|d| get(d, "classifiers")) else { continue };
                if Self::excluded(lib) {
                    continue;
                }
                natives.push(get(cls, "natives-windows").cloned());
            }
            for native in natives.into_iter().flatten() {
                let path = s(get(&native, "path"));
                let name = path.rsplit('/').next().unwrap_or("").to_string();
                let url = s(get(&native, "url"));
                self.download(&url, &native_dir, &name, true).await?;
                let file = js::path_join(&native_dir, &name);
                if sha1_file(&file).as_deref() != get(&native, "sha1").and_then(Value::as_str) {
                    self.download(&url, &native_dir, &name, true).await?;
                }
                if let Ok(f) = std::fs::File::open(&file)
                    && let Ok(mut zip) = zip::ZipArchive::new(f)
                {
                    let _ = zip.extract(&native_dir);
                }
                let _ = std::fs::remove_file(&file);
            }
            self.debug("[MCLC]: Downloaded and extracted natives");
        }
        self.debug(format!("[MCLC]: Set native path to {native_dir}"));
        Ok(native_dir)
    }

    /// Library jars into `directory` (downloaded when missing); their paths. Node starts every
    /// download at once and lists each jar when it is ready: the ones already on disk first (in
    /// order), then the downloaded ones as they finish (in order, over one connection).
    async fn download_to_directory(&mut self, directory: &str, libraries: &[Value]) -> R<Vec<String>> {
        let mut out = vec![];
        let mut later: Vec<(String, String, String)> = vec![];
        for library in libraries {
            if !truthy(Some(library)) || Self::excluded(library) {
                continue;
            }
            let lib: Vec<String> = str_prop(Some(library), "name")?.split(':').map(String::from).collect();
            let part = |i: usize| lib.get(i).cloned().unwrap_or_else(|| "undefined".into());
            let artifact = get(library, "downloads").and_then(|d| get(d, "artifact"));
            let art_path = artifact.and_then(|a| get(a, "path")).filter(|p| truthy(Some(p))).map(js::to_string);
            let (name, jar_path) = match &art_path {
                Some(p) => {
                    let parts: Vec<&str> = p.split('/').collect();
                    (parts[parts.len() - 1].to_string(), js::path_join(directory, &parts[..parts.len() - 1].join("/")))
                }
                None => {
                    let classifier = lib.get(3).filter(|c| !c.is_empty()).map_or(String::new(), |c| format!("-{c}"));
                    (format!("{}-{}{classifier}.jar", part(1), part(2)), js::path_join(directory, &format!("{}/{}/{}", part(0).replace('.', "/"), part(1), part(2))))
                }
            };
            if exists(&js::path_join(&jar_path, &name)) {
                out.push(format!("{jar_path}\\{name}"));
                continue;
            }
            let url = if truthy(get(library, "url")) {
                format!("{}{}/{}/{}/{name}", s(get(library, "url")), part(0).replace('.', "/"), part(1), part(2))
            } else {
                artifact.and_then(|a| get(a, "url")).filter(|u| truthy(Some(u))).map(js::to_string).unwrap_or_default()
            };
            later.push((url, jar_path, name));
        }
        for (url, jar_path, name) in later {
            if !url.is_empty() {
                self.download(&url, &jar_path, &name, true).await?;
            }
            out.push(format!("{jar_path}\\{name}"));
        }
        Ok(out)
    }

    async fn get_classes(&mut self, class_json: Option<&Value>) -> R<Vec<String>> {
        let dir = js::resolve(&self.ov("libraryRoot").map(js::to_string).unwrap_or_else(|| js::path_join(&self.root, "libraries")));
        let mut libs = vec![];
        let custom_libs: Vec<Value> = class_json.and_then(|c| get(c, "libraries")).and_then(Value::as_array).cloned().unwrap_or_default();
        if let Some(cj) = class_json {
            if let Some(Value::Array(maven)) = get(cj, "mavenFiles") {
                self.download_to_directory(&dir, maven).await?;
            }
            match get(cj, "libraries") {
                Some(Value::Array(_)) => {}
                None => return Err(Fail("TypeError: Cannot read properties of undefined (reading 'map')".into())),
                Some(Value::Null) => return Err(Fail("TypeError: Cannot read properties of null (reading 'map')".into())),
                Some(_) => return Err(Fail("TypeError: libraries.map is not a function".into())),
            }
            libs = self.download_to_directory(&dir, &custom_libs).await?;
        }
        let name_part = |l: &Value| s(get(l, "name")).split(':').nth(1).map(String::from);
        let parsed: Vec<Value> = get(self.version()?, "libraries")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|lib| {
                let has_artifact = truthy(get(lib, "downloads").and_then(|d| get(d, "artifact")));
                has_artifact && !Self::excluded(lib) && (class_json.is_none() || !custom_libs.iter().any(|l| name_part(l) == name_part(lib)))
            })
            .collect();
        libs.extend(self.download_to_directory(&dir, &parsed).await?);
        self.debug("[MCLC]: Collected class paths");
        Ok(libs)
    }

    fn is_legacy(&self) -> bool {
        self.version.as_ref().and_then(|v| get(v, "assets")).is_some_and(|a| a == "legacy" || a == "pre-1.6")
    }

    async fn get_assets(&mut self) -> R<()> {
        let asset_dir = js::resolve(&self.ov("assetRoot").map(js::to_string).unwrap_or_else(|| js::path_join(&self.root, "assets")));
        let asset_id = self.custom().unwrap_or_else(|| self.number());
        let indexes = js::path_join(&asset_dir, "indexes");
        let index_file = js::path_join(&indexes, &format!("{asset_id}.json"));
        if !exists(&index_file) {
            let url = s(prop(prop(Some(self.version()?), "assetIndex")?, "url")?);
            self.download(&url, &indexes, &format!("{asset_id}.json"), true).await?;
        }
        let text = read_text(&index_file).map_err(|e| Fail(format!("Error: {e}")))?;
        let index: Value = serde_json::from_str(&text).map_err(|_| Fail("SyntaxError: <invalid JSON>".into()))?;
        let objects: Vec<(String, Value)> = match get(&index, "objects") {
            Some(Value::Object(m)) => js::object_keys(m).into_iter().map(|k| (k.clone(), m[&k].clone())).collect(),
            _ => return Err(Fail("TypeError: Cannot convert undefined or null to object".into())),
        };
        // Missing objects are requested right away; ones on disk only after their checksum.
        let resource = self.url("resource");
        let (mut missing, mut mismatched) = (vec![], vec![]);
        for (_, obj) in &objects {
            let hash = str_prop(Some(obj), "hash")?;
            let sub = hash.chars().take(2).collect::<String>();
            let sub_dir = js::path_join(&js::path_join(&asset_dir, "objects"), &sub);
            let file = js::path_join(&sub_dir, &hash);
            if !exists(&file) {
                missing.push((sub, sub_dir, hash));
            } else if sha1_file(&file).as_deref() != Some(hash.as_str()) {
                mismatched.push((sub, sub_dir, hash));
            }
        }
        for (sub, sub_dir, hash) in missing.into_iter().chain(mismatched) {
            self.download(&format!("{resource}/{sub}/{hash}"), &sub_dir, &hash, true).await?;
        }
        if self.is_legacy() {
            let legacy = js::path_join(&asset_dir, "legacy");
            if exists(&legacy) {
                self.debug(format!(
                    "[MCLC]: The 'legacy' directory is no longer used as Minecraft looks for the resouces folder regardless of what is passed in the assetDirecotry launch option. I'd recommend removing the directory ({legacy})"
                ));
            }
            let legacy_dir = js::path_join(&self.root, "resources");
            self.debug(format!("[MCLC]: Copying assets over to {legacy_dir}"));
            for (asset, obj) in &objects {
                let hash = s(get(obj, "hash"));
                let sub = hash.chars().take(2).collect::<String>();
                let src = js::path_join(&js::path_join(&js::path_join(&asset_dir, "objects"), &sub), &hash);
                let mut parts: Vec<&str> = asset.split('/').collect();
                parts.pop();
                let folder = js::path_join(&legacy_dir, &parts.join("/"));
                if !exists(&folder) {
                    let _ = mkdir_p(&folder);
                }
                let dest = js::path_join(&legacy_dir, asset);
                if !exists(&dest) {
                    std::fs::copy(&src, &dest).map_err(|e| Fail(format!("Error: {}", js::fs_error_message(&e, "copyfile", &src))))?;
                }
            }
        }
        self.debug("[MCLC]: Downloaded assets");
        Ok(())
    }

    /// The game arguments with `${…}` fields filled in.
    fn get_launch_options(&mut self, modification: Option<&Value>) -> R<Vec<Value>> {
        let version = self.version()?.clone();
        let mut ty = js::spread(Some(&version));
        if let Some(m) = modification {
            ty.extend(js::spread(Some(m)));
        }
        let ty = Value::Object(ty);
        let split = |v: &Value| v.as_str().map(|s| s.split(' ').map(|x| json!(x)).collect::<Vec<_>>());
        let game_args = |v: &Value| -> R<Vec<Value>> {
            if truthy(get(v, "minecraftArguments")) {
                return Ok(split(&v["minecraftArguments"]).unwrap_or_default());
            }
            match prop(get(v, "arguments"), "game")? {
                Some(Value::Array(a)) => Ok(a.clone()),
                _ => Err(Fail("TypeError: Cannot read properties of undefined (reading 'length')".into())),
            }
        };
        let mut args: Vec<Option<Value>> = game_args(&ty)?.into_iter().map(Some).collect();
        let asset_root = js::resolve(&self.ov("assetRoot").map(js::to_string).unwrap_or_else(|| js::path_join(&self.root, "assets")));
        let asset_path = if self.is_legacy() { js::path_join(&self.root, "resources") } else { js::normalize_path(&asset_root) };
        // `minArgs || isLegacy() ? 5 : 11`
        let min_args = if self.ov("minArgs").is_some() || self.is_legacy() { 5 } else { 11 };
        if args.len() < min_args {
            args.extend(game_args(&version)?.into_iter().map(Some));
        }
        let auth = self.opt("authorization").cloned().unwrap_or(Value::Null);
        let meta = get(&auth, "meta").filter(|m| truthy(Some(m))).cloned().unwrap_or(json!({ "type": "mojang" }));
        let a = |k: &str| get(&auth, k).cloned();
        let or = |x: Option<Value>, y: Option<Value>| if truthy(x.as_ref()) { x } else { y };
        let fields: Vec<(&str, Option<Value>)> = vec![
            ("${auth_access_token}", a("access_token")),
            ("${auth_session}", a("access_token")),
            ("${auth_player_name}", a("name")),
            ("${auth_uuid}", a("uuid")),
            ("${auth_xuid}", or(get(&meta, "xuid").cloned(), a("access_token"))),
            ("${user_properties}", a("user_properties")),
            ("${user_type}", get(&meta, "type").cloned()),
            ("${version_name}", or(self.version_opt("number").cloned(), self.ov("versionName").cloned())),
            ("${assets_index_name}", or(or(self.ov("assetIndex").cloned(), self.version_opt("custom").cloned()), self.version_opt("number").cloned())),
            ("${game_directory}", Some(self.ov("gameDirectory").cloned().unwrap_or(json!(self.root)))),
            ("${assets_root}", Some(json!(asset_path))),
            ("${game_assets}", Some(json!(asset_path))),
            ("${version_type}", self.version_opt("type").cloned()),
            ("${clientid}", or(or(get(&meta, "clientId").cloned(), a("client_token")), a("access_token"))),
            ("${resolution_width}", Some(json!(856))),
            ("${resolution_height}", Some(json!(482))),
        ];
        if truthy(get(&meta, "demo")) {
            args.push(Some(json!("--demo")));
        }
        let mut i = 0;
        while i < args.len() {
            match args[i].clone() {
                Some(Value::Object(o)) => {
                    // Rule-gated arguments need `features`, which X Client never sets.
                    if !o.contains_key("rules") {
                        match o.get("value") {
                            Some(Value::Array(vals)) => args.extend(vals.iter().cloned().map(Some)),
                            v => args.push(v.cloned()),
                        }
                        args[i] = None;
                    }
                }
                Some(Value::String(x)) => {
                    if let Some((_, v)) = fields.iter().find(|(k, _)| *k == x) {
                        args[i] = v.clone();
                    }
                }
                _ => {}
            }
            i += 1;
        }
        if let Some(qp) = self.opt("quickPlay").filter(|q| truthy(Some(q))).cloned() {
            match self.format_quick_play(&qp) {
                Some(q) => args.extend(q.into_iter().map(Some)),
                None => args.push(None),
            }
        }
        self.debug("[MCLC]: Set launch options");
        Ok(args.into_iter().flatten().filter(|v| v.is_string() || v.is_number()).collect())
    }

    fn format_quick_play(&self, qp: &Value) -> Option<Vec<Value>> {
        let ty = s(get(qp, "type"));
        let flag = match ty.as_str() {
            "singleplayer" => "--quickPlaySingleplayer",
            "multiplayer" => "--quickPlayMultiplayer",
            "realms" => "--quickPlayRealms",
            "legacy" => "",
            _ => {
                self.debug("[MCLC]: quickPlay type is not valid. Valid types are: singleplayer, multiplayer, realms, legacy");
                return None;
            }
        };
        let id = get(qp, "identifier").cloned().unwrap_or(Value::Null);
        let mut out = if ty == "legacy" {
            let ids = js::to_string(&id);
            let mut parts = ids.split(':');
            let host = parts.next().unwrap_or("").to_string();
            let port = parts.next().filter(|p| !p.is_empty()).unwrap_or("25565").to_string();
            vec![json!("--server"), json!(host), json!("--port"), json!(port)]
        } else {
            vec![json!(flag), id]
        };
        if let Some(p) = get(qp, "path").filter(|p| truthy(Some(p))) {
            out.push(json!("--quickPlayPath"));
            out.push(p.clone());
        }
        Some(out)
    }

    fn memory(&self) -> (String, String) {
        let mem = match self.opt("memory").filter(|m| truthy(Some(m))) {
            Some(m) => m.clone(),
            None => {
                self.debug("[MCLC]: Memory not set! Setting 1GB as MAX!");
                json!({ "min": 512, "max": 1023 })
            }
        };
        let (max, min) = (get(&mem, "max").cloned(), get(&mem, "min").cloned());
        let (nmax, nmin) = (js::to_number(max.as_ref()), js::to_number(min.as_ref()));
        if !nmax.is_nan() && !nmin.is_nan() {
            if nmax < nmin {
                self.debug("[MCLC]: MIN memory is higher then MAX! Resetting!");
                return ("1023M".into(), "512M".into());
            }
            return (format!("{}M", js::template(max.as_ref())), format!("{}M", js::template(min.as_ref())));
        }
        (js::template(max.as_ref()), js::template(min.as_ref()))
    }
}

/// `"${java}" -version` through cmd.exe, as child_process.exec runs it: `Err` is `${error}`.
fn check_java(java: &str) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    let comspec = std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".into());
    let cmd = format!("\"{java}\" -version");
    let out = std::process::Command::new(&comspec)
        .raw_arg(format!("/d /s /c \"{cmd}\""))
        .stdin(std::process::Stdio::null())
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| format!("Error: spawn {comspec} {e}"))?;
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    if !out.status.success() {
        return Err(format!("Error: Command failed: {cmd}\n{stderr}"));
    }
    Ok(stderr)
}

/// Start the game: `Some(pid)` once Java is running (its output and exit come as `data` /
/// `close` events), `None` when the launch failed (reported as `debug` events).
pub async fn launch(options: &Value, emit: Emit) -> Option<u32> {
    let mut opts = js::spread(Some(options));
    let root = js::resolve(&js::or_empty(opts.get("root")));
    opts.insert("root".into(), json!(root));
    let mut overrides = Map::new();
    overrides.insert("detached".into(), json!(true));
    let given = opts.get("overrides").cloned().unwrap_or(Value::Null);
    overrides.extend(js::spread(Some(&given)));
    let mut url = Map::new();
    url.insert("meta".into(), json!(META));
    url.insert("resource".into(), json!(RESOURCE));
    url.insert("mavenForge".into(), json!("https://files.minecraftforge.net/maven/"));
    url.insert("defaultRepoForge".into(), json!("https://libraries.minecraft.net/"));
    url.insert("fallbackMaven".into(), json!("https://search.maven.org/remotecontent?filepath="));
    url.extend(js::spread(get(&given, "url")));
    overrides.insert("url".into(), Value::Object(url));
    opts.insert("overrides".into(), Value::Object(overrides));
    DOWNLOADED.store(false, std::sync::atomic::Ordering::SeqCst);
    let mut l = Launch { opts, root: root.clone(), directory: String::new(), version: None, emit: emit.clone(), downloaded: false };
    l.debug("[MCLC]: MCLC version 3.18.2");
    let java = l.opt("javaPath").filter(|j| truthy(Some(j))).map(js::to_string).unwrap_or_else(|| "java".into());
    match check_java(&java) {
        Err(e) => {
            l.debug(format!("[MCLC]: Couldn't start Minecraft due to: {e}"));
            emit("close", json!(1));
            return None;
        }
        Ok(stderr) => {
            static QUOTED: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new("\"(.*?)\"").unwrap());
            let v = QUOTED.captures(&stderr).map(|c| c[1].to_string()).unwrap_or_default();
            l.debug(format!("[MCLC]: Using Java version {v} {}", if stderr.contains("64-Bit") { "64-bit" } else { "32-Bit" }));
        }
    }
    match run(&mut l).await {
        Ok(args) => start_minecraft(&l, args),
        Err(Fail(e)) => {
            l.debug(format!("[MCLC]: Failed to start due to {e}, closing..."));
            None
        }
    }
}

/// Whether the last launch downloaded anything (download order isn't fixed in Node).
pub fn last_launch_downloaded() -> bool {
    DOWNLOADED.load(std::sync::atomic::Ordering::SeqCst)
}

static DOWNLOADED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

async fn run(l: &mut Launch) -> R<Vec<Value>> {
    if !exists(&l.root) {
        l.debug("[MCLC]: Attempting to create root folder");
        std::fs::create_dir(&l.root).map_err(|e| Fail(format!("Error: {}", js::fs_error_message(&e, "mkdir", &l.root))))?;
    }
    let number = l.number();
    l.directory = l.ov("directory").map(js::to_string).unwrap_or_else(|| js::path_join(&js::path_join(&l.root, "versions"), &l.custom().unwrap_or_else(|| number.clone())));
    let result = run_steps(l, &number).await;
    DOWNLOADED.store(l.downloaded, std::sync::atomic::Ordering::SeqCst);
    result
}

async fn run_steps(l: &mut Launch, number: &str) -> R<Vec<Value>> {
    l.get_version().await?;
    let mc_path = l.ov("minecraftJar").map(js::to_string).unwrap_or_else(|| match l.custom() {
        Some(c) => js::path_join(&js::path_join(&js::path_join(&l.root, "versions"), &c), &format!("{c}.jar")),
        None => js::path_join(&l.directory, &format!("{number}.jar")),
    });
    let native_path = l.get_natives().await?;
    if !exists(&mc_path) {
        l.debug("[MCLC]: Attempting to download Minecraft version jar");
        let url = s(prop(prop(prop(Some(l.version()?), "downloads")?, "client")?, "url")?);
        let dir = l.directory.clone();
        let name = format!("{}.jar", l.custom().unwrap_or_else(|| number.to_string()));
        l.download(&url, &dir, &name, true).await?;
        let text = js::stringify(l.version()?, 4);
        write_file(&js::path_join(&dir, &format!("{number}.json")), text.as_bytes()).map_err(|e| Fail(format!("Error: {e}")))?;
        l.debug("[MCLC]: Downloaded version jar and wrote version json");
    }
    let modify = match l.custom() {
        Some(c) => {
            l.debug("[MCLC]: Detected custom in options, setting custom version file");
            let file = js::path_join(&js::path_join(&js::path_join(&l.root, "versions"), &c), &format!("{c}.json"));
            let text = read_text(&file).map_err(|e| Fail(format!("Error: {e}")))?;
            Some(serde_json::from_str::<Value>(&text).map_err(|_| Fail("SyntaxError: <invalid JSON>".into()))?)
        }
        None => None,
    };
    let (max, min) = l.memory();
    let mut jvm: Vec<Value> = [
        "-XX:-UseAdaptiveSizePolicy".to_string(),
        "-XX:-OmitStackTraceInFastThrow".into(),
        "-Dfml.ignorePatchDiscrepancies=true".into(),
        "-Dfml.ignoreInvalidMinecraftCertificates=true".into(),
        format!("-Djava.library.path={native_path}"),
        format!("-Xmx{max}"),
        format!("-Xms{min}"),
        "-XX:HeapDumpPath=MojangTricksIntelDriversForPerformance_javaw.exe_minecraft.exe.heapdump".into(),
    ]
    .into_iter()
    .map(Value::String)
    .collect();
    if let Some(Value::Array(extra)) = l.opt("customArgs") {
        jvm.extend(extra.iter().cloned());
    }
    let id = l.version_id()?;
    let minor = id_part(&id, 1);
    if minor == 18.0 && id_part(&id, 2).is_nan_or_zero() {
        jvm.push(json!("-Dlog4j2.formatMsgNoLookups=true"));
    }
    if minor == 17.0 {
        jvm.push(json!("-Dlog4j2.formatMsgNoLookups=true"));
    }
    if minor < 17.0 && !jvm.iter().any(|a| js::to_string(a).contains("Dlog4j.configurationFile")) {
        let config = js::resolve(&l.ov("cwd").map(js::to_string).unwrap_or_else(|| l.root.clone()));
        if minor >= 12.0 {
            l.download("https://launcher.mojang.com/v1/objects/02937d122c86ce73319ef9975b58896fc1b491d1/log4j2_112-116.xml", &config, "log4j2_112-116.xml", true).await?;
            jvm.push(json!("-Dlog4j.configurationFile=log4j2_112-116.xml"));
        } else if minor >= 7.0 {
            l.download("https://launcher.mojang.com/v1/objects/dd2b723346a8dcd48e7f4d245f6bf09e98db9696/log4j2_17-111.xml", &config, "log4j2_17-111.xml", true).await?;
            jvm.push(json!("-Dlog4j.configurationFile=log4j2_17-111.xml"));
        }
    }
    let mut classes: Vec<String> = vec![];
    for c in l.get_classes(modify.as_ref()).await? {
        if !classes.contains(&c) {
            classes.push(c);
        }
    }
    l.debug("[MCLC]: Using ; to separate class paths");
    let file = modify.clone().unwrap_or(l.version()?.clone());
    let jar = if exists(&mc_path) { format!(";{mc_path}") } else { format!(";{}", js::path_join(&l.directory, &format!("{number}.jar"))) };
    let cp = vec![json!("-cp"), json!(format!("{}{jar}", classes.join(";"))), get(&file, "mainClass").cloned().unwrap_or(Value::Null)];
    l.debug("[MCLC]: Attempting to download assets");
    l.get_assets().await?;
    let launch_options = l.get_launch_options(modify.as_ref())?;
    let args: Vec<Value> = jvm.into_iter().chain(cp).chain(launch_options).collect();
    (l.emit)("arguments", json!(args));
    let joined = args.iter().map(|a| if a.is_null() { String::new() } else { js::to_string(a) }).collect::<Vec<_>>().join(" ");
    l.debug(format!("[MCLC]: Launching with arguments {joined}"));
    Ok(args)
}

trait NanOrZero {
    fn is_nan_or_zero(&self) -> bool;
}

impl NanOrZero for f64 {
    /// `!parseInt(x)`
    fn is_nan_or_zero(&self) -> bool {
        self.is_nan() || *self == 0.0
    }
}

/// X Client's `startMinecraft`: Java (or the wrapper command) detached, stdout / stderr into the
/// game log and `data` events, the exit code as `close`.
fn start_minecraft(l: &Launch, args: Vec<Value>) -> Option<u32> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    let java_bin = l.opt("javaPath").filter(|j| truthy(Some(j))).map(js::to_string).unwrap_or_else(|| "javaw".into());
    let wrapper = js::trim(&s(l.opt("wrapperCommand"))).to_string();
    let mut bin = java_bin.clone();
    let mut argv: Vec<String> = args.iter().map(js::to_string).collect();
    if !wrapper.is_empty() {
        let parts = crate::game_log::parse_arg_string(Some(&json!(wrapper)));
        if !parts.is_empty() {
            bin = parts[0].clone();
            argv = parts[1..].iter().cloned().chain(std::iter::once(java_bin)).chain(argv).collect();
        }
    }
    let mut cmd = std::process::Command::new(&bin);
    cmd.args(&argv).current_dir(l.ov("cwd").map(js::to_string).unwrap_or_else(|| l.root.clone()));
    if let Some(Value::Object(env)) = l.opt("customEnv") {
        for (k, v) in env {
            cmd.env(k, js::to_string(v));
        }
    }
    cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP, as Node's `detached: true` on Windows.
    cmd.creation_flags(0x0000_0008 | 0x0000_0200);
    let mut child = cmd.spawn().ok()?;
    let pid = child.id();
    let forward = |mut r: Box<dyn Read + Send>, emit: Emit| {
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match r.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let text = String::from_utf8_lossy(&buf[..n]).into_owned();
                        emit("data", json!(text));
                        crate::game_log::append_log(Some(&json!(text)), None);
                    }
                }
            }
        })
    };
    let out = child.stdout.take().map(|o| forward(Box::new(o), l.emit.clone()));
    let err = child.stderr.take().map(|e| forward(Box::new(e), l.emit.clone()));
    let emit = l.emit.clone();
    std::thread::spawn(move || {
        let code = child.wait().ok().and_then(|s| s.code());
        for h in [out, err].into_iter().flatten() {
            let _ = h.join();
        }
        emit("close", code.map_or(Value::Null, |c| json!(c)));
    });
    Some(pid)
}
