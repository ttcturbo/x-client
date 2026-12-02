//! The profile library rules from src/hooks/useLibrary.ts, applied to launcher-state.json:
//! which items the active profile owns, enabling one (and every row that is the same file),
//! removing one (kept on disk while another profile owns it), importing a local file, and
//! pointing items at their updated files.

use serde_json::{Value, json};
use xclient_core::js;

#[derive(Clone, Debug, Default)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub source: String,
    pub loader: String,
    pub version: String,
    pub description: String,
    pub added_at: f64,
    pub file_name: String,
    pub file_path: String,
    pub enabled: bool,
}

fn s(v: &Value, k: &str) -> String {
    xclient_core::js::or_empty(v.get(k))
}

fn ids(v: &Value, k: &str) -> Vec<String> {
    v.get(k).and_then(Value::as_array).map(|a| a.iter().map(|x| xclient_core::js::or_empty(Some(x))).collect()).unwrap_or_default()
}

fn library(state: &Value) -> &[Value] {
    state.get("library").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

/// The active profile's index (`activeProfileId`, else the first).
fn active_index(state: &Value) -> Option<usize> {
    let profiles = state.get("profiles")?.as_array()?;
    if profiles.is_empty() {
        return None;
    }
    let id = s(state, "activeProfileId");
    Some(profiles.iter().position(|p| s(p, "id") == id).unwrap_or(0))
}

fn active_profile(state: &Value) -> Option<&Value> {
    state.get("profiles")?.as_array()?.get(active_index(state)?)
}

fn active_profile_mut(state: &mut Value) -> Option<&mut serde_json::Map<String, Value>> {
    let i = active_index(state)?;
    state.get_mut("profiles")?.as_array_mut()?.get_mut(i)?.as_object_mut()
}

/// activeLibrary: the items the active profile owns, with its enabled flags, in library order.
pub fn active_items(state: &Value) -> Vec<Item> {
    let Some(p) = active_profile(state) else { return vec![] };
    let (owned, enabled) = (ids(p, "ownedIds"), ids(p, "enabledIds"));
    library(state)
        .iter()
        .filter(|i| owned.contains(&s(i, "id")))
        .map(|i| Item {
            id: s(i, "id"),
            title: s(i, "title"),
            kind: s(i, "kind"),
            source: s(i, "source"),
            loader: s(i, "loader"),
            version: s(i, "version"),
            added_at: xclient_core::js::to_number(i.get("addedAt")),
            description: s(i, "description"),
            file_name: s(i, "fileName"),
            file_path: s(i, "filePath"),
            enabled: enabled.contains(&s(i, "id")),
        })
        .collect()
}

/// itemFileKey: `kind:filename` lowercased, or nothing without a file name.
fn file_key(item: &Value) -> Option<String> {
    let name = s(item, "fileName");
    if name.is_empty() {
        return None;
    }
    let kind = s(item, "kind");
    Some(format!("{}:{}", if kind.is_empty() { "mod" } else { &kind }, name.to_lowercase()))
}

/// idsForSameFile: every row that is the same file as `id` (or just `id`).
fn ids_for_same_file(state: &Value, id: &str) -> Vec<String> {
    let lib = library(state);
    let Some(item) = lib.iter().find(|i| s(i, "id") == id) else { return vec![id.to_string()] };
    match file_key(item) {
        None => vec![id.to_string()],
        Some(key) => lib.iter().filter(|i| file_key(i).as_deref() == Some(&key)).map(|i| s(i, "id")).collect(),
    }
}

fn set_ids(p: &mut serde_json::Map<String, Value>, k: &str, list: Vec<String>) {
    let mut seen = std::collections::HashSet::new();
    let list: Vec<Value> = list.into_iter().filter(|x| seen.insert(x.clone())).map(Value::String).collect();
    p.insert(k.into(), Value::Array(list));
}

/// setItemEnabled on the active profile: only rows it owns change.
pub fn set_enabled(state: &mut Value, id: &str, on: bool) {
    let targets = ids_for_same_file(state, id);
    let Some(p) = active_profile_mut(state) else { return };
    let owned = ids(&Value::Object(p.clone()), "ownedIds");
    let mut enabled = ids(&Value::Object(p.clone()), "enabledIds");
    for t in targets {
        if !owned.contains(&t) {
            continue;
        }
        let has = enabled.contains(&t);
        if on && !has {
            enabled.push(t);
        } else if !on && has {
            enabled.retain(|x| *x != t);
        }
    }
    set_ids(p, "enabledIds", enabled);
}

pub enum Removal {
    NotFound,
    /// Another profile still owns it: only this profile let go.
    KeptForOtherProfile,
    /// Gone from the library: these files go from the game folder (removeGameLibraryFiles).
    Files(Value),
}

/// uninstall: drop the item (and rows for the same file) from the active profile, and from the
/// library unless another profile owns it.
pub fn uninstall(state: &mut Value, id: &str) -> Removal {
    if !library(state).iter().any(|i| s(i, "id") == id) {
        return Removal::NotFound;
    }
    let related = ids_for_same_file(state, id);
    let active = active_index(state);
    let others_own = state
        .get("profiles")
        .and_then(Value::as_array)
        .map(|ps| ps.iter().enumerate().any(|(i, p)| Some(i) != active && related.iter().any(|r| ids(p, "ownedIds").contains(r))))
        .unwrap_or(false);
    if let Some(p) = active_profile_mut(state) {
        let v = Value::Object(p.clone());
        set_ids(p, "ownedIds", ids(&v, "ownedIds").into_iter().filter(|x| !related.contains(x)).collect());
        set_ids(p, "enabledIds", ids(&v, "enabledIds").into_iter().filter(|x| !related.contains(x)).collect());
    }
    if others_own {
        return Removal::KeptForOtherProfile;
    }
    let mut removed = vec![];
    if let Some(lib) = state.get_mut("library").and_then(Value::as_array_mut) {
        lib.retain(|i| {
            let gone = related.contains(&s(i, "id"));
            if gone {
                removed.push(i.clone());
            }
            !gone
        });
    }
    let files: Vec<Value> = removed
        .iter()
        .filter(|i| s(i, "kind") != "modpack")
        .map(|i| {
            let id = s(i, "id");
            let project = id.strip_prefix("mrrp-").or_else(|| id.strip_prefix("mr-")).unwrap_or(&id);
            let project = project.strip_prefix("cf-").unwrap_or(project);
            let mut o = serde_json::Map::new();
            for (k, src) in [("fileName", "fileName"), ("filePath", "filePath"), ("kind", "kind")] {
                if let Some(v) = i.get(src) {
                    o.insert(k.into(), v.clone());
                }
            }
            o.insert("id".into(), json!(id));
            if let Some(v) = i.get("title") {
                o.insert("title".into(), v.clone());
            }
            o.insert("projectId".into(), json!(project));
            Value::Object(o)
        })
        .collect();
    Removal::Files(json!({ "files": files }))
}

/// addLocalFile: a file picked from disk joins the library (or the existing row for that file
/// is reused) and the active profile owns and enables it. Returns the item's id.
pub fn add_local_file(state: &mut Value, path: &str, size: u64, kind: &str, now_ms: f64) -> String {
    let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let existing = library(state).iter().find(|i| s(i, "kind") == kind && s(i, "filePath") == path).map(|i| s(i, "id"));
    let (mc, loader) = active_profile(state).map(|p| (s(p, "mcVersion"), s(p, "loader"))).unwrap_or_default();
    let id = match existing {
        Some(id) => id,
        None => {
            let id = format!("local-{kind}-{name}-{size}-{path}");
            static EXT: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)\.(jar|zip|mrpack)$").unwrap());
            let item = json!({
                "id": id,
                "title": EXT.replace(&name, "").into_owned(),
                "source": "local",
                "kind": kind,
                "fileName": name,
                "filePath": path,
                "version": mc,
                "loader": loader,
                "description": format!("Imported {kind}"),
                "addedAt": now_ms,
            });
            if let Value::Object(m) = state {
                let lib = m.entry("library").or_insert_with(|| json!([]));
                if let Some(a) = lib.as_array_mut() {
                    a.insert(0, item);
                }
            }
            id
        }
    };
    if let Some(p) = active_profile_mut(state) {
        let v = Value::Object(p.clone());
        let (mut owned, mut enabled) = (ids(&v, "ownedIds"), ids(&v, "enabledIds"));
        owned.push(id.clone());
        enabled.push(id.clone());
        set_ids(p, "ownedIds", owned);
        set_ids(p, "enabledIds", enabled);
    }
    id
}

/// After a mod pack installs: its row points at the saved archive and takes the pack's
/// Minecraft version / loader / message, and the active profile switches to the pack's version
/// and loader (updateActiveProfile; vanilla can't stay with mods enabled).
pub fn apply_modpack_result(state: &mut Value, id: &str, orig_name: &str, file_path: &str, file_name: &str, minecraft: &str, loader: &str, message: &str) {
    if let Some(lib) = state.get_mut("library").and_then(Value::as_array_mut) {
        for i in lib.iter_mut() {
            let hit = s(i, "id") == id || (s(i, "kind") == "modpack" && s(i, "fileName") == orig_name);
            let Some(o) = i.as_object_mut().filter(|_| hit) else { continue };
            o.insert("filePath".into(), json!(file_path));
            if !file_name.is_empty() {
                o.insert("fileName".into(), json!(file_name));
            }
            if !minecraft.is_empty() {
                o.insert("version".into(), json!(minecraft));
            }
            if !loader.is_empty() {
                o.insert("loader".into(), json!(loader));
            }
            if !message.is_empty() {
                o.insert("description".into(), json!(message));
            }
        }
    }
    if minecraft.is_empty() && loader.is_empty() {
        return;
    }
    if let Some(p) = active_profile_mut(state) {
        if !minecraft.is_empty() {
            p.insert("mcVersion".into(), json!(minecraft));
        }
        if !loader.is_empty() {
            p.insert("loader".into(), json!(loader));
        }
    }
}

/// updateItemFiles: point items at their new files (after an update), with the new version.
pub fn update_item_files(state: &mut Value, patches: &[(String, String, String)], version: &str) {
    let Some(lib) = state.get_mut("library").and_then(Value::as_array_mut) else { return };
    for i in lib.iter_mut() {
        let id = s(i, "id");
        if let Some((_, path, name)) = patches.iter().find(|(pid, _, _)| *pid == id)
            && let Some(o) = i.as_object_mut()
        {
            o.insert("filePath".into(), json!(path));
            o.insert("fileName".into(), json!(name));
            if !version.is_empty() {
                o.insert("version".into(), json!(version));
            }
        }
    }
}

/// migrateMods' keepPaths: files another profile on a different version still owns.
pub fn keep_paths(state: &Value, ids_to_update: &[String], to: &str) -> Vec<String> {
    let active = active_index(state);
    let profiles = state.get("profiles").and_then(Value::as_array).cloned().unwrap_or_default();
    ids_to_update
        .iter()
        .filter(|id| profiles.iter().enumerate().any(|(i, p)| Some(i) != active && s(p, "mcVersion") != to && ids(p, "ownedIds").contains(id)))
        .filter_map(|id| library(state).iter().find(|i| s(i, "id") == **id).map(|i| s(i, "filePath")))
        .filter(|p| !p.is_empty())
        .collect()
}

/// The search box: every word list of `fields` joined, lowercased, contains the query.
/// LibraryView searches title, description, file, source, loader and version; ImportZone the
/// first four.
pub fn matches(item: &Item, query: &str, with_loader_and_version: bool) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    let mut fields = vec![&item.title, &item.description, &item.file_name, &item.source];
    if with_loader_and_version {
        fields.push(&item.loader);
        fields.push(&item.version);
    }
    fields.into_iter().filter(|x| !x.is_empty()).map(|x| x.as_str()).collect::<Vec<_>>().join(" ").to_lowercase().contains(&q)
}

/// fileBaseName: the file name, lowercased (from the path when there's no name).
fn file_base_name(path: &str, name: &str) -> String {
    if !name.is_empty() {
        return name.to_lowercase();
    }
    path.rsplit(['/', '\\']).next().unwrap_or("").to_lowercase()
}

/// jarFamilyKey: libraries that ship under changing file names are one item.
fn jar_family_key(file_name: &str) -> &'static str {
    let n = file_name.to_lowercase();
    let n = n.strip_suffix(".jar").unwrap_or(&n);
    if n.is_empty() {
        return "";
    }
    for (prefix, key) in [("fabric-api", "fabric-api"), ("fabric-language-kotlin", "fabric-language-kotlin"), ("creativecore", "creativecore"), ("mru-", "mru"), ("cloth-config", "cloth-config"), ("architectury", "architectury")] {
        if n.starts_with(prefix) {
            return key;
        }
    }
    if n == "mru" { "mru" } else { "" }
}

/// existingItemForDownload: the library row a downloaded file belongs to, if any.
fn existing_for_download(lib: &[Value], project_id: &str, file_name: &str, file_path: &str) -> Option<String> {
    if !project_id.is_empty() {
        let mr = format!("mr-{project_id}");
        if let Some(i) = lib.iter().find(|i| s(i, "id") == mr) {
            return Some(s(i, "id"));
        }
    }
    let name = file_base_name(file_path, file_name);
    if !name.is_empty()
        && let Some(i) = lib.iter().find(|i| file_base_name(&s(i, "filePath"), &s(i, "fileName")) == name)
    {
        return Some(s(i, "id"));
    }
    let family = jar_family_key(if file_name.is_empty() { &name } else { file_name });
    if family.is_empty() {
        return None;
    }
    lib.iter()
        .find(|i| {
            let n = s(i, "fileName");
            let n = if n.is_empty() { file_base_name(&s(i, "filePath"), "") } else { n };
            jar_family_key(&n) == family
        })
        .map(|i| s(i, "id"))
}

/// The first part of installMod: the item joins the library (once) and the profile owns and
/// enables it, before anything is downloaded.
#[allow(clippy::too_many_arguments)]
pub fn add_catalog_entry(state: &mut Value, id: &str, title: &str, source: &str, kind: &str, mc: &str, loader: &str, description: &str, now_ms: f64) {
    let known = library(state).iter().any(|i| s(i, "id") == id);
    if !known && let Value::Object(m) = state {
        let mut entry = json!({ "id": id, "title": title, "source": source, "kind": kind, "version": mc, "description": description, "addedAt": now_ms });
        if kind != "resourcepack" {
            entry["loader"] = json!(loader);
        }
        if let Some(a) = m.entry("library").or_insert_with(|| json!([])).as_array_mut() {
            a.insert(0, entry);
        }
    }
    add_to_active_profile(state, &[id.to_string()]);
}

/// addToActiveProfile(ids, enable): owned and enabled, once each.
pub fn add_to_active_profile(state: &mut Value, new: &[String]) {
    let Some(p) = active_profile_mut(state) else { return };
    let v = Value::Object(p.clone());
    let (mut owned, mut enabled) = (ids(&v, "ownedIds"), ids(&v, "enabledIds"));
    for id in new.iter().filter(|i| !i.is_empty()) {
        if !owned.contains(id) {
            owned.push(id.clone());
        }
        if !enabled.contains(id) {
            enabled.push(id.clone());
        }
    }
    set_ids(p, "ownedIds", owned);
    set_ids(p, "enabledIds", enabled);
}

/// The second part of installMod, after a Modrinth download: the mod's row points at its jar, its
/// dependencies become (or update) library rows, and the profile owns them all. `files` are the
/// download's files (each `{ filePath, fileName, projectId, title, isDependency }`).
pub fn apply_download(state: &mut Value, mod_id: &str, mod_title: &str, mc: &str, loader: &str, file_path: &str, file_name: &str, files: &[Value], now_ms: f64) {
    let deps: Vec<&Value> = files.iter().filter(|f| js::truthy(f.get("isDependency"))).collect();
    let before: Vec<Value> = library(state).to_vec();
    let mut claim = vec![mod_id.to_string()];
    for f in &deps {
        let found = existing_for_download(&before, &s(f, "projectId"), &s(f, "fileName"), &s(f, "filePath"));
        let id = found.unwrap_or_else(|| if s(f, "projectId").is_empty() { String::new() } else { format!("mr-{}", s(f, "projectId")) });
        if !id.is_empty() && !claim.contains(&id) {
            claim.push(id);
        }
    }
    if let Some(lib) = state.get_mut("library").and_then(Value::as_array_mut) {
        for i in lib.iter_mut() {
            if s(i, "id") == mod_id
                && let Some(o) = i.as_object_mut()
            {
                o.insert("filePath".into(), json!(file_path));
                if !file_name.is_empty() {
                    o.insert("fileName".into(), json!(file_name));
                }
            }
        }
        for f in &deps {
            if let Some(id) = existing_for_download(lib, &s(f, "projectId"), &s(f, "fileName"), &s(f, "filePath")) {
                for i in lib.iter_mut().filter(|i| s(i, "id") == id) {
                    if let Some(o) = i.as_object_mut() {
                        if !s(f, "filePath").is_empty() {
                            o.insert("filePath".into(), json!(s(f, "filePath")));
                        }
                        if !s(f, "fileName").is_empty() {
                            o.insert("fileName".into(), json!(s(f, "fileName")));
                        }
                    }
                }
                continue;
            }
            let pid = s(f, "projectId");
            if pid.is_empty() {
                continue;
            }
            let id = format!("mr-{pid}");
            if lib.iter().any(|i| s(i, "id") == id) {
                continue;
            }
            let title = [s(f, "title"), s(f, "fileName"), id.clone()].into_iter().find(|t| !t.is_empty()).unwrap_or_default();
            lib.insert(
                0,
                json!({
                    "id": id, "title": title, "source": "modrinth", "kind": "mod", "version": mc, "loader": loader,
                    "filePath": s(f, "filePath"), "fileName": s(f, "fileName"),
                    "description": format!("Required by {mod_title}"), "addedAt": now_ms,
                }),
            );
        }
    }
    add_to_active_profile(state, &claim);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> Value {
        json!({
            "library": [
                { "id": "mr-sodium", "title": "Sodium", "kind": "mod", "source": "modrinth", "fileName": "sodium.jar", "filePath": "C:\\lib\\sodium.jar" },
                { "id": "disk-mod-sodium.jar-1", "title": "sodium", "kind": "mod", "source": "local", "fileName": "SODIUM.jar" },
                { "id": "mr-iris", "title": "Iris", "kind": "mod", "source": "modrinth", "fileName": "iris.jar", "filePath": "C:\\lib\\iris.jar" },
                { "id": "rp", "title": "Faithful", "kind": "resourcepack", "fileName": "faithful.zip" }
            ],
            "profiles": [
                { "id": "a", "name": "A", "mcVersion": "1.21.4", "loader": "fabric", "ownedIds": ["mr-sodium", "disk-mod-sodium.jar-1", "mr-iris", "rp"], "enabledIds": ["mr-sodium", "mr-iris"] },
                { "id": "b", "name": "B", "mcVersion": "1.20.1", "loader": "fabric", "ownedIds": ["mr-iris"], "enabledIds": ["mr-iris"] }
            ],
            "activeProfileId": "a"
        })
    }

    #[test]
    fn active_items_and_toggling_the_same_file() {
        let mut st = state();
        let items = active_items(&st);
        assert_eq!(items.len(), 4);
        assert!(items[0].enabled && !items[1].enabled);
        set_enabled(&mut st, "mr-sodium", false);
        assert_eq!(st["profiles"][0]["enabledIds"], json!(["mr-iris"]));
        // Enabling the disk row turns on the Modrinth row of the same file too.
        set_enabled(&mut st, "disk-mod-sodium.jar-1", true);
        assert_eq!(st["profiles"][0]["enabledIds"], json!(["mr-iris", "mr-sodium", "disk-mod-sodium.jar-1"]));
        assert_eq!(st["profiles"][1]["enabledIds"], json!(["mr-iris"]), "other profiles untouched");
    }

    #[test]
    fn removing() {
        let mut st = state();
        assert!(matches!(uninstall(&mut st, "mr-iris"), Removal::KeptForOtherProfile));
        assert_eq!(st["library"].as_array().unwrap().len(), 4);
        assert!(!ids(&st["profiles"][0], "ownedIds").contains(&"mr-iris".to_string()));
        let Removal::Files(f) = uninstall(&mut st, "mr-sodium") else { panic!("files") };
        assert_eq!(f["files"].as_array().unwrap().len(), 2, "both rows for sodium.jar");
        assert_eq!(f["files"][0]["projectId"], "sodium");
        assert_eq!(st["library"].as_array().unwrap().len(), 2);
        assert_eq!(ids(&st["profiles"][0], "ownedIds"), vec!["rp"]);
        assert!(matches!(uninstall(&mut st, "nope"), Removal::NotFound));
    }

    #[test]
    fn importing_and_updating() {
        let mut st = state();
        let id = add_local_file(&mut st, "D:\\mods\\Zoomify-2.1.jar", 1234, "mod", 5.0);
        assert_eq!(id, "local-mod-Zoomify-2.1.jar-1234-D:\\mods\\Zoomify-2.1.jar");
        assert_eq!(st["library"][0]["title"], "Zoomify-2.1");
        assert_eq!(st["library"][0]["version"], "1.21.4");
        assert!(ids(&st["profiles"][0], "enabledIds").contains(&id));
        // Importing the same path again reuses the row.
        assert_eq!(add_local_file(&mut st, "D:\\mods\\Zoomify-2.1.jar", 1234, "mod", 6.0), id);
        assert_eq!(st["library"].as_array().unwrap().len(), 5);

        assert_eq!(keep_paths(&st, &["mr-iris".into(), "mr-sodium".into()], "1.21.5"), vec!["C:\\lib\\iris.jar"]);
        update_item_files(&mut st, &[("mr-iris".into(), "C:\\lib\\iris-2.jar".into(), "iris-2.jar".into())], "1.21.5");
        let iris = st["library"].as_array().unwrap().iter().find(|i| i["id"] == "mr-iris").unwrap();
        assert_eq!(iris["fileName"], "iris-2.jar");
        assert_eq!(iris["version"], "1.21.5");
    }

    #[test]
    fn modpack_result_updates_row_and_profile() {
        let mut st = state();
        let id = add_local_file(&mut st, r"D:\packs\Fabulous.mrpack", 99, "modpack", 1.0);
        apply_modpack_result(&mut st, &id, "Fabulous.mrpack", r"C:\lib\Fabulous.mrpack", "Fabulous.mrpack", "1.21.1", "fabric", "Installed Fabulous");
        let row = &st["library"][0];
        assert_eq!(row["filePath"], r"C:\lib\Fabulous.mrpack");
        assert_eq!(row["version"], "1.21.1");
        assert_eq!(row["description"], "Installed Fabulous");
        assert_eq!(st["profiles"][0]["mcVersion"], "1.21.1");
        assert_eq!(st["profiles"][1]["mcVersion"], "1.20.1", "other profiles untouched");
        // Nothing to take from the pack: the profile stays as it was.
        apply_modpack_result(&mut st, &id, "x", r"C:\lib\F.mrpack", "", "", "", "");
        assert_eq!(st["profiles"][0]["mcVersion"], "1.21.1");
    }

    #[test]
    fn catalog_install_claims_dependencies() {
        let mut st = state();
        add_catalog_entry(&mut st, "mr-lithium", "Lithium", "modrinth", "mod", "1.21.4", "fabric", "Fast", 1.0);
        assert_eq!(st["library"][0]["id"], "mr-lithium");
        assert!(ids(&st["profiles"][0], "enabledIds").contains(&"mr-lithium".to_string()));
        // Again: no second row.
        add_catalog_entry(&mut st, "mr-lithium", "Lithium", "modrinth", "mod", "1.21.4", "fabric", "Fast", 2.0);
        assert_eq!(st["library"].as_array().unwrap().iter().filter(|i| i["id"] == "mr-lithium").count(), 1);
        let files = vec![
            json!({ "filePath": r"C:liblithium.jar", "fileName": "lithium.jar", "isDependency": false }),
            json!({ "filePath": r"C:libabric-api-0.1.jar", "fileName": "fabric-api-0.1.jar", "projectId": "P7dR8mSH", "title": "Fabric API", "isDependency": true }),
            json!({ "filePath": r"C:libiris-new.jar", "fileName": "iris.jar", "projectId": "zzz", "isDependency": true }),
        ];
        apply_download(&mut st, "mr-lithium", "Lithium", "1.21.4", "fabric", r"C:liblithium.jar", "lithium.jar", &files, 3.0);
        let lib = st["library"].as_array().unwrap();
        let get = |id: &str| lib.iter().find(|i| i["id"] == id).cloned().unwrap();
        assert_eq!(get("mr-lithium")["fileName"], "lithium.jar");
        assert_eq!(get("mr-P7dR8mSH")["description"], "Required by Lithium");
        // iris.jar is a file the library already has under mr-iris: updated, not duplicated.
        assert_eq!(get("mr-iris")["filePath"], r"C:libiris-new.jar");
        assert!(!lib.iter().any(|i| i["id"] == "mr-zzz"));
        let enabled = ids(&st["profiles"][0], "enabledIds");
        assert!(enabled.contains(&"mr-P7dR8mSH".to_string()) && enabled.contains(&"mr-iris".to_string()));
        // A new fabric-api build maps onto the same library family.
        assert_eq!(existing_for_download(lib, "", "fabric-api-0.2.jar", ""), Some("mr-P7dR8mSH".to_string()));
    }

    #[test]
    fn search_box() {
        let items = active_items(&state());
        assert!(matches(&items[0], "  SOD ", true));
        assert!(matches(&items[0], "modrinth", true));
        assert!(!matches(&items[0], "iris", true));
        let mut x = items[0].clone();
        x.loader = "fabric".into();
        assert!(matches(&x, "fabric", true) && !matches(&x, "fabric", false));
    }
}
