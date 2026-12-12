//! Every Minecraft Java version for the top bar's MC picker (src/data/versions.ts and
//! useMinecraftVersions): the cached list (or the built-in fallback) first, then Mojang's manifest.

use serde_json::{Value, json};
use std::sync::{LazyLock, Mutex};

#[derive(Clone, Debug)]
pub struct McVersion {
    pub id: String,
    /// release, snapshot, old_beta or old_alpha
    pub kind: String,
    pub loaders: Vec<&'static str>,
}

const ALL: [&str; 5] = ["fabric", "forge", "neoforge", "quilt", "vanilla"];
const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

pub fn loaders_for(id: &str, kind: &str) -> Vec<&'static str> {
    if kind == "old_alpha" || kind == "old_beta" {
        return vec!["vanilla"];
    }
    let b = id.as_bytes();
    let year = b.len() >= 4 && b[0].is_ascii_digit() && b[1].is_ascii_digit() && b[2] == b'.' && b[3].is_ascii_digit();
    let minor = id.strip_prefix("1.").map(|r| r.split(|c: char| !c.is_ascii_digit()).next().unwrap_or("").to_string());
    let modern = minor.as_deref().is_some_and(|m| m.len() == 2 && (("14".."20").contains(&m) || m.starts_with('2')));
    if year || modern {
        return ALL.to_vec();
    }
    if minor.as_deref().is_some_and(|m| matches!(m, "8" | "9" | "10" | "11" | "12" | "13")) {
        return vec!["forge", "vanilla"];
    }
    vec!["vanilla"]
}

fn fallback() -> Vec<McVersion> {
    let mut v: Vec<McVersion> = [
        "26.3", "26.2", "26.1", "1.21.8", "1.21.7", "1.21.6", "1.21.5", "1.21.4", "1.21.3", "1.21.1", "1.21", "1.20.6", "1.20.4", "1.20.1",
    ]
    .iter()
    .map(|id| McVersion { id: id.to_string(), kind: "release".into(), loaders: ALL.to_vec() })
    .collect();
    for id in ["1.19.4", "1.19.2", "1.18.2"] {
        v.push(McVersion { id: id.into(), kind: "release".into(), loaders: vec!["fabric", "forge", "quilt", "vanilla"] });
    }
    v.push(McVersion { id: "1.16.5".into(), kind: "release".into(), loaders: vec!["fabric", "forge", "vanilla"] });
    v.push(McVersion { id: "26.3-snapshot-6".into(), kind: "snapshot".into(), loaders: ALL.to_vec() });
    v
}

fn cache_file() -> std::path::PathBuf {
    std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("xclient-rs").join("mc-versions.json")
}

fn from_manifest(m: &Value) -> Vec<McVersion> {
    m.get("versions")
        .and_then(Value::as_array)
        .map(|l| {
            l.iter()
                .filter_map(|v| {
                    let id = v.get("id")?.as_str()?.to_string();
                    let t = v.get("type").and_then(Value::as_str).unwrap_or("snapshot");
                    let kind = if matches!(t, "release" | "snapshot" | "old_beta" | "old_alpha") { t } else { "snapshot" };
                    Some(McVersion { loaders: loaders_for(&id, kind), id, kind: kind.into() })
                })
                .collect()
        })
        .unwrap_or_default()
}

static LIST: LazyLock<Mutex<(Vec<McVersion>, bool)>> = LazyLock::new(|| {
    let cached = std::fs::read_to_string(cache_file()).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).map(|v| from_manifest(&v)).filter(|l| l.len() >= 50);
    Mutex::new((cached.unwrap_or_else(fallback), false))
});

/// The list as it stands, and whether the live manifest has loaded.
pub fn list() -> (Vec<McVersion>, bool) {
    LIST.lock().unwrap().clone()
}

/// Fetch Mojang's manifest once (off the UI thread); `done` runs when it lands.
pub async fn refresh() -> Result<(), String> {
    let task = xclient_core::http::runtime().spawn(async move { xclient_core::http::get_json_following(MANIFEST_URL, &[("Accept".into(), "application/json".into())]).await });
    let m = task.await.map_err(|e| e.to_string())??;
    let list = from_manifest(&m);
    if list.is_empty() {
        return Err("Version manifest was empty".into());
    }
    let slim = json!({ "versions": list.iter().map(|v| json!({ "id": v.id, "type": v.kind })).collect::<Vec<_>>() });
    let f = cache_file();
    let _ = std::fs::create_dir_all(f.parent().unwrap());
    let _ = std::fs::write(f, slim.to_string());
    *LIST.lock().unwrap() = (list, true);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::loaders_for;
    #[test]
    fn loader_rules() {
        assert_eq!(loaders_for("26.3", "release").len(), 5);
        assert_eq!(loaders_for("1.21.4", "release").len(), 5);
        assert_eq!(loaders_for("1.14", "release").len(), 5);
        assert_eq!(loaders_for("1.12.2", "release"), vec!["forge", "vanilla"]);
        assert_eq!(loaders_for("1.7.10", "release"), vec!["vanilla"]);
        assert_eq!(loaders_for("b1.7.3", "old_beta"), vec!["vanilla"]);
        assert_eq!(loaders_for("24w14a", "snapshot"), vec!["vanilla"]);
    }
}
