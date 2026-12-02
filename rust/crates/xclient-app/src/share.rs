//! Share profile code (src/data/profileShare.ts + importProfileCode in useLibrary.ts): the
//! active profile as a pack on a paste host, named by a short `XSH…` code, and importing one
//! (or an old `XCP1:` code) as a new profile. The React page's local code cache is left out.

use crate::library::{normalize_memory, TEXT_FIELDS};
use base64::Engine;
use serde_json::{Map, Value, json};
use xclient_core::js;

pub const SHORT_PREFIX: &str = "XSH";
const SHORT_MAX: usize = 20;
const B36: &[u8; 36] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";

fn s(v: &Value, k: &str) -> String {
    js::or_empty(v.get(k))
}

fn clean(code: &str) -> String {
    code.trim().to_uppercase().chars().filter(|c| c.is_ascii_digit() || c.is_ascii_uppercase()).collect()
}

pub fn is_short_code(code: &str) -> bool {
    let c = clean(code);
    c.starts_with(SHORT_PREFIX) && c.len() >= 5 && c.len() <= SHORT_MAX
}

/// utf8ToBase36: the bytes as one big number.
fn to_base36(text: &str) -> String {
    let mut n: Vec<u8> = text.bytes().skip_while(|b| *b == 0).collect();
    if n.is_empty() {
        return "0".into();
    }
    let mut out = vec![];
    while !n.is_empty() {
        let mut rem = 0u32;
        let mut next = Vec::with_capacity(n.len());
        for b in &n {
            let cur = rem * 256 + *b as u32;
            let q = (cur / 36) as u8;
            rem = cur % 36;
            if !next.is_empty() || q != 0 {
                next.push(q);
            }
        }
        out.push(B36[rem as usize]);
        n = next;
    }
    out.reverse();
    String::from_utf8(out).unwrap()
}

fn from_base36(encoded: &str) -> Result<String, String> {
    let mut n: Vec<u8> = vec![]; // big-endian
    for ch in clean(encoded).bytes() {
        let digit = B36.iter().position(|c| *c == ch).ok_or("Invalid share code")? as u32;
        let mut carry = digit;
        for b in n.iter_mut().rev() {
            let cur = *b as u32 * 36 + carry;
            *b = (cur & 0xff) as u8;
            carry = cur >> 8;
        }
        while carry > 0 {
            n.insert(0, (carry & 0xff) as u8);
            carry >>= 8;
        }
    }
    Ok(String::from_utf8_lossy(&n).into_owned())
}

pub fn paste_id_to_code(paste_id: &str) -> Result<String, String> {
    let code = format!("{SHORT_PREFIX}{}", to_base36(paste_id));
    if is_short_code(&code) { Ok(code) } else { Err("Share host returned an unusable id.".into()) }
}

pub fn code_to_paste_id(code: &str) -> Result<String, String> {
    let c = clean(code);
    let Some(rest) = c.strip_prefix(SHORT_PREFIX) else { return Err("Invalid short share code.".into()) };
    let id = from_base36(rest)?;
    if id.is_empty() { Err("Invalid short share code.".into()) } else { Ok(id) }
}

/// buildProfileSharePack: the profile's settings and the items it owns, enabled ones first.
pub fn build_pack(state: &Value, now_ms: f64) -> Option<Value> {
    let profiles = state.get("profiles")?.as_array()?;
    let active = s(state, "activeProfileId");
    let p = profiles.iter().find(|p| s(p, "id") == active).or_else(|| profiles.first())?;
    let ids = |k: &str| -> Vec<String> { p.get(k).and_then(Value::as_array).map(|a| a.iter().map(|x| js::or_empty(Some(x))).collect()).unwrap_or_default() };
    let enabled = ids("enabledIds");
    let owned = if p.get("ownedIds").is_some_and(Value::is_array) { ids("ownedIds") } else { enabled.clone() };
    let mut items: Vec<Value> = state
        .get("library")
        .and_then(Value::as_array)
        .map(|l| l.iter().filter(|i| owned.contains(&s(i, "id"))).map(|i| {
            let mut m = Map::new();
            for k in ["id", "title", "source", "kind", "version", "loader", "fileName", "iconUrl", "description"] {
                if let Some(v) = i.get(k).filter(|v| !v.is_null()) {
                    m.insert(k.into(), v.clone());
                }
            }
            Value::Object(m)
        }).collect())
        .unwrap_or_default();
    // Array.sort is stable: enabled items first, library order within each group.
    items.sort_by_key(|i| !enabled.contains(&s(i, "id")));
    Some(json!({
        "v": 1,
        "app": "x-client",
        "exportedAt": now_ms,
        "profile": {
            "name": s(p, "name"),
            "mcVersion": s(p, "mcVersion"),
            "loader": s(p, "loader"),
            "memoryMaxGb": normalize_memory(p.get("memoryMaxGb"), 4.0),
        },
        "items": items,
    }))
}

/// assertPack: the checks and clean-up applied to any pack that comes in.
pub fn assert_pack(v: &Value) -> Result<Value, String> {
    if !v.is_object() {
        return Err("Invalid profile code.".into());
    }
    if v.get("v") != Some(&json!(1)) || v.get("app") != Some(&json!("x-client")) || !js::truthy(v.get("profile")) {
        return Err("This code is not an X Client profile share.".into());
    }
    let p = &v["profile"];
    if s(p, "name").is_empty() || s(p, "mcVersion").is_empty() || s(p, "loader").is_empty() {
        return Err("Profile code is missing required settings.".into());
    }
    let Some(items) = v.get("items").and_then(Value::as_array) else { return Err("Profile code is missing the mods list.".into()) };
    let items: Vec<Value> = items
        .iter()
        .filter(|i| i.is_object() && !s(i, "id").is_empty() && !s(i, "title").is_empty() && !s(i, "kind").is_empty())
        .map(|i| {
            let mut m = Map::new();
            m.insert("id".into(), json!(s(i, "id")));
            m.insert("title".into(), json!(s(i, "title")));
            m.insert("source".into(), json!(if s(i, "source").is_empty() { "local".to_string() } else { s(i, "source") }));
            m.insert("kind".into(), json!(s(i, "kind")));
            for k in ["version", "loader", "fileName", "iconUrl", "description"] {
                if !s(i, k).is_empty() {
                    m.insert(k.into(), json!(s(i, k)));
                }
            }
            Value::Object(m)
        })
        .collect();
    Ok(json!({
        "v": 1,
        "app": "x-client",
        "exportedAt": v.get("exportedAt").filter(|x| x.is_number()).cloned().unwrap_or(json!(0)),
        "profile": {
            "name": s(p, "name"),
            "mcVersion": s(p, "mcVersion"),
            "loader": s(p, "loader"),
            "memoryMaxGb": normalize_memory(p.get("memoryMaxGb"), 4.0),
        },
        "items": items,
    }))
}

/// decodeProfileShareCode: a legacy `XCP1:` code is the pack as base64url JSON.
pub fn decode_long(raw: &str) -> Result<Value, String> {
    let t: String = raw.split_whitespace().collect();
    if t.is_empty() {
        return Err("Paste an X Client profile code first.".into());
    }
    let t = t.trim_matches(|c| c == '"' || c == '\'');
    let payload = if t.len() >= 5 && t[..5].eq_ignore_ascii_case("XCP1:") { &t[5..] } else { t };
    let bad = || "Invalid profile code. Check the code and try again.".to_string();
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).map_err(|_| bad())?;
    let parsed: Value = serde_json::from_slice(&bytes).map_err(|_| bad())?;
    assert_pack(&parsed)
}

/// What a code resolves to before any network: a legacy pack, or the paste id to fetch.
pub enum Resolved {
    Pack(Value),
    PasteId(String),
}

pub fn resolve(raw: &str) -> Result<Resolved, String> {
    let t: String = raw.split_whitespace().collect();
    let t = t.trim_matches(|c| c == '"' || c == '\'').to_string();
    if t.is_empty() {
        return Err("Paste an X Client profile code first.".into());
    }
    let upper: String = t.to_uppercase().chars().filter(|c| c.is_ascii_digit() || c.is_ascii_uppercase() || *c == ':').collect();
    if upper.starts_with("XCP1:") {
        return decode_long(&t).map(Resolved::Pack);
    }
    if is_short_code(&upper) {
        return code_to_paste_id(&upper).map(Resolved::PasteId);
    }
    if (4..=16).contains(&t.len()) && t.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Ok(Resolved::PasteId(t));
    }
    decode_long(&t).map(Resolved::Pack).map_err(|_| "Invalid profile code. Use a short XSH… code from X Client.".to_string())
}

pub struct Imported {
    pub name: String,
    pub items: usize,
    pub local_only: usize,
}

/// importProfileCode: add the pack's new items to the library, then a new profile (a unique
/// name) owning and enabling all of them, which becomes the active profile.
pub fn import_pack(state: &mut Value, pack: &Value, now_ms: f64) -> Option<Imported> {
    let items = pack["items"].as_array()?.clone();
    let lib = state.get_mut("library")?.as_array_mut()?;
    let mut ids: Vec<String> = vec![];
    for it in &items {
        let id = s(it, "id");
        ids.push(id.clone());
        if lib.iter().any(|x| s(x, "id") == id) {
            continue;
        }
        let local = s(it, "source") == "local";
        let mut m = Map::new();
        m.insert("id".into(), json!(id));
        m.insert("title".into(), json!(s(it, "title")));
        m.insert("source".into(), json!(s(it, "source")));
        m.insert("kind".into(), json!(s(it, "kind")));
        m.insert("version".into(), json!(if s(it, "version").is_empty() { s(&pack["profile"], "mcVersion") } else { s(it, "version") }));
        m.insert("loader".into(), json!(if s(it, "loader").is_empty() { s(&pack["profile"], "loader") } else { s(it, "loader") }));
        for k in ["fileName", "iconUrl"] {
            if !s(it, k).is_empty() {
                m.insert(k.into(), json!(s(it, k)));
            }
        }
        let d = s(it, "description");
        m.insert(
            "description".into(),
            json!(if !d.is_empty() { d } else if local { "Imported from a share code. Re-add the file if needed".into() } else { "Imported from share code".to_string() }),
        );
        m.insert("addedAt".into(), json!(now_ms));
        lib.insert(0, Value::Object(m));
    }
    let want = s(&pack["profile"], "name");
    let profiles = state.get("profiles")?.as_array()?;
    let taken: Vec<String> = profiles.iter().map(|p| s(p, "name").to_lowercase()).collect();
    let mut name = want.clone();
    if taken.contains(&name.to_lowercase()) {
        let mut n = 2;
        while taken.contains(&format!("{want} ({n})").to_lowercase()) {
            n += 1;
        }
        name = format!("{want} ({n})");
    }
    let id = crate::library::create_profile(state, Some(&name), false, now_ms)?;
    // create_profile copied the old active profile's settings; the pack's win.
    let list = state.get_mut("profiles")?.as_array_mut()?;
    let p = list.iter_mut().find(|p| s(p, "id") == id)?;
    let uniq: Vec<Value> = {
        let mut seen = std::collections::HashSet::new();
        ids.iter().filter(|i| seen.insert((*i).clone())).map(|i| json!(i)).collect()
    };
    p["mcVersion"] = pack["profile"]["mcVersion"].clone();
    p["loader"] = pack["profile"]["loader"].clone();
    p["memoryMaxGb"] = pack["profile"]["memoryMaxGb"].clone();
    p["ownedIds"] = Value::Array(uniq.clone());
    p["enabledIds"] = Value::Array(uniq);
    for k in TEXT_FIELDS {
        p[k] = json!("");
    }
    Some(Imported { name, items: items.len(), local_only: items.iter().filter(|i| s(i, "source") == "local").count() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_codes_round_trip() {
        for id in ["AbC12", "q7Zx", "Zz9Qq01"] {
            let code = paste_id_to_code(id).unwrap();
            assert!(code.starts_with("XSH") && is_short_code(&code), "{code}");
            assert_eq!(code_to_paste_id(&code).unwrap(), id);
            assert_eq!(code_to_paste_id(&format!(" {} ", code.to_lowercase())).unwrap(), id, "case and spaces");
        }
        assert!(code_to_paste_id("ABC123").is_err());
        assert!(!is_short_code("XSH"));
    }

    #[test]
    fn matches_the_react_encoding() {
        // utf8ToBase36("a") = 97 in base 36 = "2P"
        assert_eq!(to_base36("a"), "2P");
        assert_eq!(from_base36("2P").unwrap(), "a");
    }

    fn state() -> Value {
        json!({
            "library": [
                { "id": "m1", "title": "Sodium", "kind": "mod", "source": "modrinth", "fileName": "sodium.jar", "iconUrl": "http://i" },
                { "id": "m2", "title": "Mine", "kind": "mod", "source": "local" },
                { "id": "m3", "title": "Other", "kind": "mod", "source": "modrinth" }
            ],
            "profiles": [
                { "id": "a", "name": "Alpha", "mcVersion": "1.21.4", "loader": "fabric", "memoryMaxGb": 6, "ownedIds": ["m1", "m2"], "enabledIds": ["m2"] },
                { "id": "b", "name": "Beta", "mcVersion": "1.20.1", "loader": "forge", "memoryMaxGb": 4, "ownedIds": ["m3"], "enabledIds": [] }
            ],
            "activeProfileId": "a"
        })
    }

    #[test]
    fn pack_export_and_import() {
        let st = state();
        let pack = build_pack(&st, 5.0).unwrap();
        assert_eq!(pack["profile"]["name"], "Alpha");
        let ids: Vec<&str> = pack["items"].as_array().unwrap().iter().map(|i| i["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["m2", "m1"], "enabled first");
        assert!(pack["items"][1].get("iconUrl").is_some());
        assert!(assert_pack(&pack).is_ok());

        // Import it into a state that already has "Alpha" and m1 but not m2.
        let mut other = state();
        other["library"].as_array_mut().unwrap().retain(|i| i["id"] != "m2");
        let got = import_pack(&mut other, &assert_pack(&pack).unwrap(), 9.0).unwrap();
        assert_eq!(got.name, "Alpha (2)");
        assert_eq!((got.items, got.local_only), (2, 1));
        assert_eq!(other["library"][0]["id"], "m2");
        assert_eq!(other["library"][0]["description"], "Imported from a share code. Re-add the file if needed");
        assert_eq!(other["library"].as_array().unwrap().len(), 3, "m1 was already there");
        let p = other["profiles"].as_array().unwrap().last().unwrap();
        assert_eq!(p["memoryMaxGb"], 6.0);
        assert_eq!(p["ownedIds"], json!(["m2", "m1"]));
        assert_eq!(p["enabledIds"], json!(["m2", "m1"]));
        assert_eq!(other["activeProfileId"], p["id"]);
    }

    #[test]
    fn pack_checks_and_legacy_codes() {
        assert_eq!(assert_pack(&json!({ "v": 2 })).unwrap_err(), "This code is not an X Client profile share.");
        assert_eq!(assert_pack(&json!({ "v": 1, "app": "x-client", "profile": { "name": "x" } })).unwrap_err(), "Profile code is missing required settings.");
        let pack = build_pack(&state(), 1.0).unwrap();
        let long = format!("XCP1:{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(pack.to_string()));
        match resolve(&long).unwrap() {
            Resolved::Pack(p) => assert_eq!(p["items"].as_array().unwrap().len(), 2),
            _ => panic!("legacy code is a pack"),
        }
        assert!(matches!(resolve("XSH2P").unwrap(), Resolved::PasteId(id) if id == "a"));
        assert!(matches!(resolve("AbC12").unwrap(), Resolved::PasteId(_)));
        assert!(resolve("   ").is_err());
        assert!(resolve("not a code!!").is_err());
    }
}
