//! X Client core: launcher logic ported from the Electron backend (electron/*.cjs).
//! Each module is checked against the Node original by the parity harness in rust/parity.

pub mod clock;
pub mod http;
pub mod incompatible_mods;
pub mod js;
pub mod launcher_store;
pub mod mod_ops;
pub mod modrinth_jar;
pub mod options_vault;
pub mod playtime;
pub mod resource_packs;
