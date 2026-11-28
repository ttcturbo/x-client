//! Port of electron/incompatibleMods.cjs: read Fabric / Minecraft logs for incompatible-mod
//! failures and build X Client's own error screen (Fabric's Swing window is suppressed).
//!
//! The regexes are the Node ones, compiled through `js::regex` so they mean the same thing.

use crate::js;
use serde_json::{Value, json};
use std::sync::LazyLock;

macro_rules! re {
    ($name:ident, $pat:expr) => {
        static $name: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(&$pat, true));
    };
}

const Q: &str = "['‘’]";
re!(LOCKED, r"being used by another process|Error analyzing \[|Mod discovery failed");
re!(HIT, r"incompatible mods found|incompatible fabric mods|ModResolutionException|are incompatible with the game|incompatible with each other");
re!(ISSUE, r"Mod ['']([^'']+)['']\s+\(([^)]+)\)\s+(\S+)\s+([^\n]+)");
re!(
    WRONG_MC,
    r"requires\s+(?:any\s+)?([\d.]+(?:\.x)?)\s+version\s+of\s+['']?Minecraft['']?[^.\n]*?[.,]?\s*but\s+the\s+version\s+currently\s+present\s+is\s+([\d.]+)"
);
re!(FABRIC_API, r"fabric-api|fabric api");
re!(UPDATE_BEFORE, format!(r"incompatible with any version before\s+(\S+?)\s+of mod\s+{Q}([^'‘’]+){Q}\s+\(([^)]+)\)"));
re!(UPDATE_REQUIRES, format!(r"requires version\s+(\S+?)\s+or later of (?:mod\s+)?{Q}?([^'‘’(,\n]+?){Q}?\s+\(([^)]+)\),\s*but only the wrong version is present"));
re!(UPDATE_REPLACE, format!(r"Replace mod\s+{Q}([^'‘’]+){Q}\s+\(([^)]+)\)\s+\S+\s+with version\s+(\S+?)\s+or later"));
re!(REQ, format!(r"Mod\s+{Q}[^'‘’]+{Q}\s+\(([^)]+)\)\s+\S+\s+requires[^\n]*?of\s+(?:mod\s+)?{Q}?([^'‘’(,\n]+?){Q}?(?:\s+\(([^)]+)\))?,\s*which is missing"));
re!(INSTALL, r"Install\s+([^,\n]+),\s*version\s+([^\n]+)");
re!(LOCK_FILE, r"Error analyzing \[[^\]]*[/\\]([^/\\]+\.jar)\]");
re!(DETAIL_LINE, r"incompatible mods|ModResolutionException|incompatible with|Mod discovery failed|Error analyzing");

struct Issue {
    title: String,
    slug: String,
    version: String,
    reason: String,
}

fn g(c: &regex::Captures, i: usize) -> String {
    c.get(i).map_or("", |m| m.as_str()).to_string()
}

/// `s.replace(re, '')` for a pattern anchored at the end: drop trailing chars in `set`.
fn trim_trailing(s: &str, set: &[char]) -> String {
    s.trim_end_matches(|c| set.contains(&c)).to_string()
}

/// `null` when the logs show no incompatible-mod failure.
pub fn parse_incompatible_mods(chunks: &[Option<String>]) -> Value {
    let text = chunks
        .iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    if text.is_empty() {
        return Value::Null;
    }
    let locked = LOCKED.is_match(&text);
    let hit = HIT.is_match(&text);
    if !hit && !locked {
        return Value::Null;
    }

    let mut issues: Vec<Issue> = Vec::new();
    let mut seen_issues: Vec<String> = Vec::new();
    for c in ISSUE.captures_iter(&text) {
        let title = js::trim(&g(&c, 1)).to_string();
        let slug = js::trim(&g(&c, 2)).to_string();
        let version = js::trim(&g(&c, 3)).to_string();
        let reason = js::trim(&trim_trailing(&js::collapse_ws(&g(&c, 4), " "), &['.', '!'])).to_string();
        let key = if slug.is_empty() { title.to_lowercase() } else { slug.to_lowercase() };
        if title.is_empty() {
            continue;
        }
        if seen_issues.contains(&key) {
            let prev = issues
                .iter_mut()
                .find(|i| (if i.slug.is_empty() { &i.title } else { &i.slug }).to_lowercase() == key);
            if let Some(prev) = prev {
                if !reason.is_empty() && !prev.reason.contains(&reason) {
                    prev.reason = format!("{}. {}", prev.reason, js::capitalize_first(&reason));
                }
            }
            continue;
        }
        seen_issues.push(key);
        issues.push(Issue { title, slug, version, reason });
        if issues.len() >= 16 {
            break;
        }
    }

    let mut fixes: Vec<Value> = Vec::new();
    let mut seen_fixes: Vec<String> = Vec::new();
    // Fabric: "requires any 26.2.x version of 'Minecraft', but the version currently present is 26.3"
    for c in WRONG_MC.captures_iter(&text) {
        let required = js::trim(&g(&c, 1)).to_string();
        let present = js::trim(&g(&c, 2)).to_string();
        let related = issues.iter().any(|i| FABRIC_API.is_match(&format!("{} {} {}", i.title, i.slug, i.reason)))
            || FABRIC_API.is_match(&text);
        if !related || seen_fixes.iter().any(|s| s == "fabric-api") {
            continue;
        }
        seen_fixes.push("fabric-api".into());
        fixes.push(json!({
            "kind": "install",
            "modId": "fabric-api",
            "version": present,
            "label": format!("Fabric API for Minecraft {present} (was {required})"),
        }));
    }

    // A mod too old for another one: updating the old mod is the fix that sticks.
    let mut updated: Vec<String> = Vec::new();
    for (n, re) in [&*UPDATE_BEFORE, &*UPDATE_REQUIRES, &*UPDATE_REPLACE].into_iter().enumerate() {
        for c in re.captures_iter(&text) {
            let (version, title, mod_id) = if n == 2 { (g(&c, 3), g(&c, 1), g(&c, 2)) } else { (g(&c, 1), g(&c, 2), g(&c, 3)) };
            let id = js::trim(&mod_id).to_string();
            let key = id.to_lowercase();
            if id.is_empty() || seen_fixes.contains(&key) {
                continue;
            }
            seen_fixes.push(key.clone());
            updated.push(key);
            let v = trim_trailing(&version, &['.', ',', '!']);
            fixes.push(json!({
                "kind": "update",
                "modId": id,
                "version": v,
                "label": format!("{} {v} or later", js::trim(&title)),
            }));
        }
    }

    // When the requiring mod is being updated anyway, its new version decides what it needs.
    let mut needed_by_updated: Vec<String> = Vec::new();
    for c in REQ.captures_iter(&text) {
        if !updated.contains(&js::trim(&g(&c, 1)).to_lowercase()) {
            continue;
        }
        let dep = if c.get(3).is_some_and(|m| !m.as_str().is_empty()) { g(&c, 3) } else { g(&c, 2) };
        needed_by_updated.push(js::trim(&dep).to_lowercase());
    }

    for c in INSTALL.captures_iter(&text) {
        let mod_id = js::trim(&g(&c, 1)).to_string();
        if needed_by_updated.contains(&mod_id.to_lowercase()) {
            continue;
        }
        let version = install_version(&g(&c, 2));
        let key = mod_id.to_lowercase();
        if mod_id.is_empty() || seen_fixes.contains(&key) {
            continue;
        }
        seen_fixes.push(key);
        let label = if version.is_empty() { mod_id.clone() } else { format!("{mod_id} {version} or later") };
        fixes.push(json!({ "kind": "install", "modId": mod_id, "version": version, "label": label }));
        if fixes.len() >= 12 {
            break;
        }
    }

    let mut mods: Vec<Value> = issues
        .iter()
        .map(|i| json!({ "title": i.title, "slug": i.slug, "version": i.version }))
        .collect();

    for c in LOCK_FILE.captures_iter(&text) {
        let file_name = js::trim(&g(&c, 1)).to_string();
        let key = file_name.to_lowercase();
        if file_name.is_empty() || seen_issues.contains(&key) {
            continue;
        }
        seen_issues.push(key);
        let title = file_name[..file_name.len() - 4].to_string(); // ends in .jar (any case)
        mods.push(json!({ "title": title, "slug": "", "version": "" }));
        issues.push(Issue {
            title,
            slug: String::new(),
            version: String::new(),
            reason: "This jar was locked by another Minecraft process.".into(),
        });
        if mods.len() >= 16 {
            break;
        }
    }

    let lines = js::split_crlf(&text);
    let detail_lines = match lines.iter().position(|l| DETAIL_LINE.is_match(l)) {
        Some(idx) => &lines[idx.saturating_sub(1)..(idx + 24).min(lines.len())],
        None => &lines[lines.len().saturating_sub(24)..],
    };
    let detail = js::utf16_prefix(&detail_lines.join("\n"), 2200).to_string();

    let missing = !fixes.is_empty();
    let outdated = fixes.iter().any(|f| f["kind"] == "update");
    let subtitle = if locked && !issues.iter().any(|i| !i.slug.is_empty()) {
        "A leftover Minecraft process had a mod file locked. Close the game, then Play again."
    } else if outdated {
        "Minecraft closed before the world loaded. A mod is too old for the others; X Client can update it."
    } else if missing {
        "Minecraft closed before the world loaded. A few mods are missing something they need."
    } else {
        "Minecraft closed before the world loaded. These mods cannot run together."
    };

    json!({
        "title": "Incompatible mods",
        "subtitle": subtitle,
        "mods": mods,
        "issues": issues.iter().map(|i| json!({ "title": i.title, "slug": i.slug, "version": i.version, "reason": i.reason })).collect::<Vec<_>>(),
        "fixes": fixes,
        "detail": detail,
    })
}

/// `v.trim().replace(/\.+\s*$/, '').replace(/\s+or later\s*$/i, '').trim()`
fn install_version(raw: &str) -> String {
    static DOTS: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\.+\s*$", false));
    static OR_LATER: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\s+or later\s*$", true));
    let v = js::trim(raw);
    let v = DOTS.replace(v, "");
    let v = OR_LATER.replace(&v, "");
    js::trim(&v).to_string()
}
