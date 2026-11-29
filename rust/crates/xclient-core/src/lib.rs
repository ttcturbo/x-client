//! X Client core: launcher logic ported from the Electron backend (electron/*.cjs).
//! Each module is checked against the Node original by the parity harness in rust/parity.

pub mod appearance;
pub mod cape_gallery;
pub mod cape_provider;
pub mod clock;
pub mod cosmetics;
pub mod elytra_bake;
pub mod game_font;
pub mod http;
pub mod hud_bridge;
pub mod incompatible_mods;
pub mod java_runtime;
pub mod js;
pub mod launcher_store;
pub mod mod_download;
pub mod mod_migrate;
pub mod mod_ops;
pub mod mod_sanitize;
pub mod modpacks;
pub mod modrinth_jar;
pub mod nbt;
pub mod options_vault;
pub mod perf_mods;
pub mod performance;
pub mod playtime;
pub mod png;
pub mod privacy;
pub mod resource_packs;
pub mod servers;
pub mod shaders;
pub mod skindex;
pub mod skinmc_capes;
pub mod totem;
pub mod totem_texture;
pub mod video_bridge;
pub mod x_totem;
