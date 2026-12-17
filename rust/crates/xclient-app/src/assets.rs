//! The React app's one-colour inline SVG icons as gpui assets, so `svg().path("icons/<name>.svg")`
//! draws them in any `text_color` (hover and active colours included). Markup copied from the
//! components (Sidebar.tsx ICONS, TitleBar.tsx, SelectMenu.tsx, TopBar.tsx, ...).

use gpui::{AssetSource, SharedString};
use std::borrow::Cow;

/// (name, viewBox, solid, stroke width, inner markup)
const ICONS: &[(&str, &str, bool, &str, &str)] = &[
    ("play", "0 0 24 24", true, "0", r#"<path d="M8 5v14l11-7L8 5z"/>"#),
    ("logs", "0 0 24 24", false, "2", r#"<path d="M4 5h16M4 12h16M4 19h10"/>"#),
    ("browse", "0 0 24 24", false, "2", r#"<circle cx="11" cy="11" r="7"/><path d="M20 20l-3-3"/>"#),
    ("library", "0 0 24 24", false, "2", r#"<path d="M4 19.5A2.5 2.5 0 016.5 17H20"/><path d="M6.5 2H20v20H6.5A2.5 2.5 0 014 19.5v-15A2.5 2.5 0 016.5 2z"/>"#),
    ("packs", "0 0 24 24", false, "2", r#"<path d="M21 16V8a2 2 0 00-1-1.73l-7-4a2 2 0 00-2 0l-7 4A2 2 0 003 8v8a2 2 0 001 1.73l7 4a2 2 0 002 0l7-4A2 2 0 0021 16z"/><path d="M3.3 7L12 12l8.7-5M12 22V12"/>"#),
    ("resources", "0 0 24 24", false, "2", r#"<rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/>"#),
    ("shaders", "0 0 24 24", false, "2", r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>"#),
    ("skins", "0 0 24 24", false, "2", r#"<circle cx="12" cy="8" r="3.2"/><path d="M6.5 20c.8-3.2 2.9-5 5.5-5s4.7 1.8 5.5 5"/><path d="M16.5 4.5l1.2-1.2M18.8 7H20.5M16.5 9.5l1.2 1.2"/>"#),
    ("screenshots", "0 0 24 24", false, "2", r#"<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="10" r="2"/><path d="M21 16l-5-5-9 9"/>"#),
    ("settings", "0 0 24 24", false, "2", r#"<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 00.3 1.8l.1.1a2 2 0 11-2.8 2.8l-.1-.1a1.7 1.7 0 00-1.8-.3 1.7 1.7 0 00-1 1.5V21a2 2 0 11-4 0v-.1a1.7 1.7 0 00-1.1-1.5 1.7 1.7 0 00-1.8.3l-.1.1a2 2 0 11-2.8-2.8l.1-.1a1.7 1.7 0 00.3-1.8 1.7 1.7 0 00-1.5-1H3a2 2 0 110-4h.1a1.7 1.7 0 001.5-1.1 1.7 1.7 0 00-.3-1.8l-.1-.1a2 2 0 112.8-2.8l.1.1a1.7 1.7 0 001.8.3H9a1.7 1.7 0 001-1.5V3a2 2 0 114 0v.1a1.7 1.7 0 001 1.5 1.7 1.7 0 001.8-.3l.1-.1a2 2 0 112.8 2.8l-.1.1a1.7 1.7 0 00-.3 1.8V9c.2.7.8 1.2 1.5 1.2H21a2 2 0 110 4h-.1a1.7 1.7 0 00-1.5 1z"/>"#),
    ("about", "0 0 24 24", false, "2", r#"<circle cx="12" cy="12" r="9"/><path d="M12 10v7M12 7h.01"/>"#),
    // TitleBar.tsx window buttons (10x10)
    ("win-min", "0 0 10 10", false, "1.2", r#"<path d="M1 5h8"/>"#),
    ("win-max", "0 0 10 10", false, "1.2", r#"<rect x="1.5" y="1.5" width="7" height="7"/>"#),
    ("win-restore", "0 0 10 10", false, "1.1", r#"<path d="M3 2h5v5H3V2zm-1 1v5h5"/>"#),
    ("win-close", "0 0 10 10", false, "1.2", r#"<path d="M2 2l6 6M8 2L2 8"/>"#),
    // SelectMenu.tsx chevron (stroke 2.5)
    ("chevron", "0 0 24 24", false, "2.5", r#"<path d="M6 9l6 6 6-6"/>"#),
    ("check", "0 0 24 24", false, "2.5", r#"<path d="M5 12.5l4.5 4.5L19 7.5"/>"#),
    ("trash", "0 0 24 24", false, "2", r#"<path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/>"#),
    ("signout", "0 0 24 24", false, "2", r#"<path d="M10 4H5v16h5M15 8l4 4-4 4M19 12H9"/>"#),
    ("plus", "0 0 24 24", false, "2", r#"<path d="M12 5v14M5 12h14"/>"#),
    ("close", "0 0 24 24", false, "2", r#"<path d="M6 6l12 12M18 6L6 18"/>"#),
    ("user", "0 0 24 24", false, "2", r#"<circle cx="12" cy="8" r="4"/><path d="M4.5 20.5c1-4 4-6 7.5-6s6.5 2 7.5 6"/>"#),
    // The loaders in the top bar's menu.
    ("loader-fabric", "0 0 24 24", false, "2", r#"<path d="M12 3l9 9-9 9-9-9 9-9z"/><path d="M7.5 7.5l9 9M16.5 7.5l-9 9"/>"#),
    ("loader-forge", "0 0 24 24", false, "2", r#"<path d="M3 7h18v3c-3 0-5 1-6 4v2h2v3H7v-3h2v-2c-1-2-3-3-6-3V7z"/>"#),
    ("loader-neoforge", "0 0 24 24", false, "2", r#"<path d="M3 10h18v2c-3 0-5 1-6 3v1h2v3H7v-3h2v-1c-1-2-3-3-6-3v-2z"/><path d="M12 2v4M7 3l1.5 3M17 3l-1.5 3"/>"#),
    ("loader-quilt", "0 0 24 24", false, "2", r#"<rect x="4" y="4" width="16" height="16" rx="2"/><path d="M12 4v16M4 12h16M4 8l4-4M12 8l4-4M4 20l8-8M12 20l8-8"/>"#),
    ("loader-vanilla", "0 0 24 24", false, "2", r#"<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9L12 3z"/><path d="M4 7.5l8 4.5 8-4.5M12 12v9"/>"#),
    // TopBar.tsx search
    ("search", "0 0 24 24", false, "2", r#"<circle cx="11" cy="11" r="7"/><path d="M20 20l-3-3"/>"#),
];

/// TotemNavIcon.tsx: a 16x16 pixel totem in four shades.
const TOTEM: &str = r#"<path opacity="0.42" d="M4 3h1v1h-1zM11 3h1v1h-1zM4 4h1v1h-1zM11 4h1v1h-1zM4 5h1v1h-1zM11 5h1v1h-1zM4 6h1v1h-1zM11 6h1v1h-1zM4 7h1v1h-1zM11 7h1v1h-1zM5 8h1v1h-1zM10 8h1v1h-1zM4 9h1v1h-1zM11 9h1v1h-1zM14 9h1v1h-1zM2 10h2v1h-2zM12 10h2v1h-2zM11 11h1v1h-1zM4 12h1v1h-1zM11 12h1v1h-1zM5 13h1v1h-1zM10 13h1v1h-1zM5 14h1v1h-1zM10 14h1v1h-1zM7 15h2v1h-2z"/><path opacity="0.6" d="M5 1h6v1h-6zM4 2h1v1h-1zM11 2h1v1h-1zM6 6h1v1h-1zM10 6h1v1h-1zM1 8h4v1h-4zM11 8h4v1h-4zM1 9h1v1h-1zM4 10h1v1h-1zM11 10h1v1h-1zM4 11h1v1h-1zM5 12h6v1h-6zM6 15h1v1h-1zM9 15h1v1h-1z"/><path opacity="0.8" d="M5 4h2v1h-2zM9 4h2v1h-2zM6 5h3v1h-3zM10 5h1v1h-1zM5 6h1v1h-1zM9 6h1v1h-1zM5 7h2v1h-2zM9 7h2v1h-2zM6 8h1v1h-1zM9 8h1v1h-1zM3 9h1v1h-1zM6 9h5v1h-5zM12 9h2v1h-2zM10 10h1v1h-1zM6 11h5v1h-5zM6 13h4v1h-4zM6 14h4v1h-4z"/><path opacity="1" d="M5 2h6v1h-6zM5 3h6v1h-6zM7 4h2v1h-2zM5 5h1v1h-1zM9 5h1v1h-1zM7 6h2v1h-2zM7 7h2v1h-2zM7 8h2v1h-2zM2 9h1v1h-1zM5 9h1v1h-1zM5 10h5v1h-5zM5 11h1v1h-1z"/>"#;

pub struct Assets;

pub fn svg_for(name: &str) -> Option<String> {
    if name == "totems" {
        return Some(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="black" shape-rendering="crispEdges">{TOTEM}</svg>"#));
    }
    let (_, vb, solid, w, inner) = ICONS.iter().find(|i| i.0 == name)?;
    let paint = if *solid { r#"fill="black" stroke="none""#.to_string() } else { format!(r#"fill="none" stroke="black" stroke-width="{w}" stroke-linecap="butt""#) };
    Some(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vb}" {paint}>{inner}</svg>"#))
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let name = path.strip_prefix("icons/").and_then(|p| p.strip_suffix(".svg"));
        Ok(name.and_then(svg_for).map(|s| Cow::Owned(s.into_bytes())))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(if path.is_empty() || path.starts_with("icons") {
            ICONS.iter().map(|i| format!("icons/{}.svg", i.0).into()).chain(std::iter::once("icons/totems.svg".into())).collect()
        } else {
            vec![]
        })
    }
}

/// `svg()` for one of the icons above.
pub fn icon(name: &str) -> gpui::Svg {
    use gpui::Styled;
    gpui::svg().path(format!("icons/{name}.svg")).flex_none()
}
