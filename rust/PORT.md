# Rust + GPUI port

The Electron app keeps shipping while this is built. A module is **done** only when the
parity harness shows the Rust port behaving exactly like the Node original: same return
values, same files on disk, same HTTP requests, across several random seeds. "It compiles"
and "the unit tests pass" don't count.

```powershell
node rust/parity/run.cjs                          # every ported module
node rust/parity/run.cjs httpGet --seed 7         # one module, replay a seed
node rust/parity/live-modrinth.cjs                # real Modrinth: byte-identical jars
.\rust\cargo.ps1 test                             # Rust unit tests
.\rust\cargo.ps1 run -p xclient-app               # the GPUI window
```

`cargo.ps1` keeps build output in `%LOCALAPPDATA%\xclient-rs\target`, outside OneDrive.

## Layout

| Path | What |
|---|---|
| `crates/xclient-core` | Launcher logic, one module per `electron/*.cjs` |
| `crates/xclient-core/src/js.rs` | JS semantics the Node code relies on (`Number()`, `JSON.stringify`, `trimEnd`, `path.win32.basename`) |
| `crates/xclient-parity` | Runs calls from the harness through the Rust code |
| `crates/xclient-app` | GPUI shell (proof of concept so far) |
| `parity/run.cjs` | The harness: same calls to Node and Rust, compares everything |
| `parity/cases/*.cjs` | Hand-picked edge cases + seeded random cases per module |
| `parity/lib/mockServer.cjs` | Local server that stalls, cuts connections, loops redirects, fakes Modrinth |

## Status

| Module | Status | How it was checked |
|---|---|---|
| resourcePacks | ✅ done | ~37,000 random cases, 7 seeds: options.txt edits, pack.mcmeta zips of every shape |
| httpGet | ✅ done | 5 seeds of random call sequences against the mock server (timeouts, cuts, redirects, Cancel, offline counter); requests identical |
| modrinthJar | ✅ done | 4 seeds × 500 cases against a fake Modrinth + cache fixtures; live Modrinth gives byte-identical jars |
| optionsVault | ✅ done | 5 seeds × 2250 cases: odd line endings, BOM, numeric/`__proto__` keys, broken vaults, options.txt as a folder |
| launcherStore | ✅ done | 5 seeds × 600 cases: state files of every JSON shape, odd `activeProfileId` values |
| playtime | ✅ done | 5 seeds × 300 scripts on a fake clock: sessions, checkpoints, crash recovery of an orphaned session |
| modOps | ✅ done | 3 seeds × 500 scripts: pending queue (incl. ops that stay stuck), blocklist + its mtime cache |
| incompatibleMods | ✅ done | 5 seeds × 1000 generated Fabric crash logs; `coverage.cjs` confirms install/update fixes, merged reasons and locked jars all occur |
| GPUI shell | 🟡 proof of concept | Window opens and draws; button calls the core over the network runtime (`--smoke`) |

### Bugs the harness found in the shipping Electron app (fixed in Node too)

1. **Pack names with `$` were corrupted in options.txt.** `text.replace(re, line)` treats
   `$&`, `$1`, `$$` as patterns. Fixed in `resourcePacks.cjs` and `performance.cjs`.
2. **Interrupted downloads left truncated jars.** `downloadFile` wrote straight to the final
   path, so a dropped connection left a broken jar (and wiped a good cached one).
   `modrinthJar` then trusted any jar over 1000 bytes. Now downloads go to `.part` and are
   renamed when complete.
3. **One dropped connection could count as two failures** (req + res error), tripping
   "Modrinth offline" after a single bad download, and mid-body timeouts were reported as
   generic errors instead of `ETIMEDOUT`. Each request now settles once, with the right reason.
4. **The incompatible-mods screen could show half an emoji** where the log excerpt is cut at
   2200 characters. The cut now keeps whole characters.

### Known, deliberate differences

Files X Client writes itself, in shapes it never writes, aren't fuzzed: a playtime.json whose
`profiles` is an array or whose rows aren't objects, a profile named `__proto__`. Node does
odd things there (writes into `Object.prototype`); the Rust port starts a fresh row instead.

### Checking the checks

`node rust/parity/coverage.cjs` counts which paths the random cases actually reach, so a PASS
can't come from every case taking the boring branch.

## Order

Leaves first, so each port can be checked on its own before anything builds on it.

**Next (no internal deps):** modSanitize (zip), elytraBake, totemTexture, xTotem,
hudBridgeInject, videoModBridge, capeGallery, appearance, psHost, privacy

**Then:** modMigrate, modDownload, perfMods, gameFont, discs, modpacks, servers (NBT:
`prismarine-nbt`), javaRuntime, performance, winFocus, winInput, stallWatch, shaders,
skindex, skinmcCapes, cosmetics, totem

**Needs a Rust replacement for an npm package:**
- auth: `msmc` → Microsoft/Xbox/Minecraft sign-in flow
- launchGame: `minecraft-launcher-core` → version manifest, libraries, assets, natives, JVM args
- discordPresence: `discord-rpc` → Discord IPC pipe
- modMenu: `uiohook-napi` → global keyboard hook (windows crate)
- discs/totem: `ffmpeg-static` → keep shipping ffmpeg.exe and call it

**Last:** launchGame, gameCommands, screenshots, recording, videoOverlay, modMenu, capeSync,
capeReview, capeProviderInject, skins, appUpdate, then main.cjs → the GPUI app and the React
views rebuilt as GPUI views, one screen at a time.

**Not ported:** preload.cjs, overlayPreload.cjs, videoOverlayPreload.cjs. They only bridge
Electron's renderer to Node; GPUI views call the core directly.
