//! Port of electron/capeProviderInject.cjs: install the Cape Provider mod (and Fabric API when
//! missing) and point its config at X Client's cape CDN, so other players see custom capes.

use crate::http::NetError;
use crate::{js, modrinth_jar, privacy};
use serde_json::{Map, Value, json};
use std::path::Path;
use std::sync::LazyLock;

const CACHE_DIR_NAME: &str = "cape-provider-cache";

fn api_base() -> String {
    std::env::var("XCLIENT_CAPE_API").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "https://exorcism.site/xclient".into())
}

/// Where Cape Provider fetches X Client capes (`$id` is filled in by the mod).
pub fn cape_provider_uri_template() -> String {
    format!("{}/capes/$id.png", api_base())
}

/// The version, its `26.1` parent, and 1.21.1 / 1.21 for other 1.21.x (duplicates dropped;
/// an empty version stays, as in Node).
pub fn version_candidates(mc: &str) -> Vec<String> {
    let v = js::trim(mc).to_string();
    let mut out = vec![v.clone()];
    let parts: Vec<&str> = v.split('.').collect();
    if parts.len() >= 3 {
        out.push(parts[..2].join("."));
    }
    if v.starts_with("1.21.") && v != "1.21.1" && v != "1.21" {
        out.push("1.21.1".into());
        out.push("1.21".into());
    }
    let mut uniq: Vec<String> = Vec::new();
    for s in out {
        if !uniq.contains(&s) {
            uniq.push(s);
        }
    }
    uniq
}

type Res<T> = Result<T, String>;

fn read_dir_names(dir: &str) -> Res<Vec<String>> {
    let rd = std::fs::read_dir(dir).map_err(|e| js::fs_error_message(&e, "scandir", dir))?;
    Ok(rd.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
}

fn copy(from: &str, to: &str) -> Res<()> {
    std::fs::copy(from, to).map(|_| ()).map_err(|e| js::fs_error_message(&e, "copyfile", from))
}

fn install_jar_to_mods(mods_dir: &str, jar: &str, pattern: &regex::Regex) -> Res<String> {
    std::fs::create_dir_all(mods_dir).map_err(|e| js::fs_error_message(&e, "mkdir", mods_dir))?;
    let base = js::win32_basename(jar).to_string();
    for name in read_dir_names(mods_dir)? {
        if pattern.is_match(&name) && name != base {
            let p = js::path_join(mods_dir, &name);
            if !Path::new(&p).is_dir() {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
    let dest = js::path_join(mods_dir, &base);
    copy(jar, &dest)?;
    Ok(dest)
}

/// Cape Provider's config.json: X Client first among the providers, local capes before it,
/// everything the player set up kept.
pub fn write_cape_provider_config(game_dir: &str) -> Res<String> {
    let cfg_dir = js::path_join(game_dir, r"config\cape-provider");
    std::fs::create_dir_all(&cfg_dir).map_err(|e| js::fs_error_message(&e, "mkdir", &cfg_dir))?;
    let cfg = js::path_join(&cfg_dir, "config.json");
    let existing = if Path::new(&cfg).exists() { std::fs::read(&cfg).ok().and_then(|b| privacy::parse_utf8_json(&b)).unwrap_or(json!({})) } else { json!({}) };
    if existing.is_null() {
        // A config.json holding `null`: Node reads `existing.remoteCustomProviders` and throws.
        return Err("TypeError: Cannot read properties of null (reading 'remoteCustomProviders')".into());
    }
    // `{ ...existing }`: an array spreads its indices, anything else that isn't an object nothing.
    let mut next: Map<String, Value> = match &existing {
        Value::Object(m) => m.clone(),
        Value::Array(a) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v.clone())).collect(),
        Value::String(s) => s.encode_utf16().enumerate().map(|(i, u)| (i.to_string(), json!(String::from_utf16_lossy(&[u])))).collect(),
        _ => Map::new(),
    };
    let mut providers: Vec<Value> = match existing.get("remoteCustomProviders") {
        Some(Value::Array(a)) => a.iter().filter(|p| p.get("id").and_then(Value::as_str) != Some("xclient")).cloned().collect(),
        _ => Vec::new(),
    };
    providers.insert(0, json!({ "id": "xclient", "name": "X Client", "uriTemplate": cape_provider_uri_template(), "textureResolverId": "sprite" }));
    let skip = ["xclient", "xclient-worn", "local-simple-fs-default", "local-simple-fs-xclientworn", "minecraft-capes"];
    let rest: Vec<Value> = match existing.get("activeProviderIds").filter(|v| js::truthy(Some(v))) {
        None => Vec::new(),
        Some(Value::Array(a)) => a.iter().filter(|id| js::truthy(Some(id)) && !id.as_str().is_some_and(|s| skip.contains(&s))).cloned().collect(),
        Some(_) => return Err("TypeError: (existing.activeProviderIds || []).filter is not a function".into()),
    };
    let mut active: Vec<Value> = Vec::new();
    for id in [json!("local-simple-fs-default"), json!("local-simple-fs-xclientworn"), json!("xclient")].into_iter().chain(rest).chain([json!("minecraft-capes"), json!("mod-cape-provider")]) {
        if !active.contains(&id) {
            active.push(id);
        }
    }
    let animated = existing.get("animatedCapesHandling").filter(|v| js::truthy(Some(v))).cloned().unwrap_or(json!("ON"));
    for (k, v) in [
        ("remoteCustomProviders", json!(providers)),
        ("activateExternalProvidersOnInitialLoad", json!(true)),
        ("onlyLoadForSelf", json!(false)),
        ("useDefaultProvider", json!(true)),
        ("loadSimpleLocalProvidersFromFilesystem", json!(true)),
        ("activeProviderIds", json!(active)),
        ("animatedCapesHandling", animated),
    ] {
        next.insert(k.into(), v);
    }
    std::fs::write(&cfg, js::stringify(&Value::Object(next), 2)).map_err(|e| js::fs_error_message(&e, "open", &cfg))?;
    Ok(cfg)
}

/// A modrinthJar result as the Node object.
pub fn jar_json(r: &modrinth_jar::JarResult) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("ok".into(), json!(r.ok));
    if let Some(p) = &r.jar_path {
        m.insert("jarPath".into(), json!(p.to_string_lossy()));
    }
    if let Some(v) = &r.version {
        m.insert("version".into(), json!(v));
    }
    if let Some(g) = &r.game_version {
        m.insert("gameVersion".into(), json!(g));
    }
    m.insert("projectSlug".into(), json!(r.project_slug));
    if r.from_cache {
        m.insert("fromCache".into(), json!(true));
    }
    if let Some(msg) = &r.message {
        m.insert("message".into(), json!(msg));
    }
    m
}

pub enum CapeError {
    Cancelled,
    Fs(String),
}

impl From<String> for CapeError {
    fn from(e: String) -> Self {
        CapeError::Fs(e)
    }
}

async fn resolve(slug: &str, mc: &str, cache: &str) -> Result<Map<String, Value>, CapeError> {
    match modrinth_jar::resolve_modrinth_jar(slug, &version_candidates(mc), &["fabric".to_string()], Path::new(cache)).await {
        Ok(r) => Ok(jar_json(&r)),
        Err(NetError::Cancelled) => Err(CapeError::Cancelled),
        Err(e) => Err(CapeError::Fs(e.to_string())),
    }
}

/// Install Cape Provider (and Fabric API only when there is none) and write its config.
pub async fn ensure_cape_provider(app_data: &str, game_dir: &str, mc_version: Option<&Value>, log: &mut dyn FnMut(String)) -> Result<Value, CapeError> {
    static FABRIC: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"^fabric-api.*\.jar$", true));
    static CAPE: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"^cape-provider.*\.jar$", true));
    static DISABLED: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\.disabled$", true));
    let mc = js::or_empty(mc_version);
    let cache = js::path_join(app_data, &format!(r".xclient\{CACHE_DIR_NAME}"));
    let mods = js::path_join(game_dir, "mods");
    std::fs::create_dir_all(&mods).map_err(|e| js::fs_error_message(&e, "mkdir", &mods))?;

    let existing_fabric = read_dir_names(&mods)?.into_iter().find(|n| FABRIC.is_match(n));
    let (fabric_jar, fabric_version) = match &existing_fabric {
        Some(name) => {
            log(format!("[X Client] Using existing Fabric API · {name}"));
            (js::path_join(&mods, name), json!(name))
        }
        None => {
            let api = resolve("fabric-api", &mc, &cache).await?;
            if api.get("ok") != Some(&json!(true)) {
                log(format!("[X Client] {} Cape sharing needs Fabric API.", js::template(api.get("message"))));
                return Ok(Value::Object(api));
            }
            let src = js::to_string(&api["jarPath"]);
            let dest = js::path_join(&mods, js::win32_basename(&src));
            copy(&src, &dest)?;
            let version = api.get("version").cloned().unwrap_or(Value::Null);
            log(format!("[X Client] Installed Fabric API {} (required by Cape Provider)", js::template(api.get("version"))));
            (dest, version)
        }
    };

    let existing_cape = read_dir_names(&mods)?.into_iter().find(|n| CAPE.is_match(n) && !DISABLED.is_match(n));
    let (cape_jar, cape_meta) = match &existing_cape {
        Some(name) => {
            write_cape_provider_config(game_dir)?;
            log(format!("[X Client] Using existing Cape Provider · {name}"));
            let mut m = Map::new();
            m.insert("version".into(), json!(name));
            if let Some(v) = mc_version {
                m.insert("gameVersion".into(), v.clone());
            }
            (js::path_join(&mods, name), m)
        }
        None => {
            let cape = resolve("cape-provider", &mc, &cache).await?;
            if cape.get("ok") != Some(&json!(true)) {
                log(format!("[X Client] {}", js::template(cape.get("message"))));
                return Ok(Value::Object(cape));
            }
            (install_jar_to_mods(&mods, &js::to_string(&cape["jarPath"]), &CAPE)?, cape)
        }
    };

    let cfg = write_cape_provider_config(game_dir)?;
    log(format!(
        "[X Client] Cape sharing ready · Fabric API {} + Cape Provider {} (MC {})",
        js::template(Some(&fabric_version)),
        js::template(cape_meta.get("version")),
        js::template(cape_meta.get("gameVersion"))
    ));
    log(format!("[X Client] Mods: {}, {}", js::win32_basename(&fabric_jar), js::win32_basename(&cape_jar)));
    log(format!("[X Client] Cape Provider config: {cfg}"));
    let mut out = Map::new();
    out.insert("ok".into(), json!(true));
    out.insert("jarPath".into(), json!(cape_jar));
    out.insert("fabricApiJar".into(), json!(fabric_jar));
    out.insert("configPath".into(), json!(cfg));
    for (k, v) in cape_meta {
        out.insert(k, v);
    }
    Ok(Value::Object(out))
}
