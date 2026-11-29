# Rust + GPUI port

The Electron app keeps shipping while this is built. A module is **done** only when the
parity harness shows the Rust port behaving exactly like the Node original: same return
values, same files on disk, same HTTP requests, across several random seeds. "It compiles"
and "the unit tests pass" don't count.

```powershell
node rust/parity/run.cjs                          # every ported module
node rust/parity/run.cjs httpGet --seed 7         # one module, replay a seed
node rust/parity/live-modrinth.cjs                # real Modrinth: byte-identical jars
node rust/parity/coverage.cjs                     # which paths the random cases reach
node rust/parity/cache-check.cjs                  # Node and Rust share the jar cache file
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
| `parity/lib/mockServer.cjs` | Local server that stalls, cuts connections, loops redirects, fakes Modrinth (versions, projects, search, hash lookups, jar downloads) |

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
| privacy | ✅ done | 5 seeds: privacy.json of every shape, odd patches, no-Electron-app case |
| appearance | ✅ done | 5 seeds: odd scales/colours/unknown keys; accent palette checked against the renderer snippet's CSS variables for random colours |
| capeGallery | ✅ done | 5 seeds: missing files, odd fields, page/limit edge values; sort uses ICU collation like `localeCompare` |
| elytraBake (+ PNG reader/writer) | ✅ done | 5 seeds: PNG reader on odd/broken files (colour types, filters, palettes, short data, bad zlib, masked chunk names); elytra baking on many cape sizes and the designed-elytra marker |
| xTotem | ✅ done | 5 seeds of accent colours; every frame pixel-identical (trig via `libm`, fdlibm like V8) |
| totemTexture | ✅ done | 5 seeds: classic/slim/legacy skins, sprites, big pictures, broken files; shipped, missing and odd templates |
| hudBridgeInject | ✅ done | 5 seeds of install scripts across MC versions/loaders, bundled/26.3/dev jars, newer/older/locked jars in mods; HUD JSON bridges on a fake clock |
| modSanitize | ✅ done | 5 seeds (9000 cases): range/filename judges, fabric.mod.json reading incl. nested jars, whole mods folders sanitized; `cache-check.cjs` confirms each side reads the jar cache file the other wrote |
| perfMods | ✅ done | 5 seeds: FPS Boost on/off over random mods folders (wrong-version, disabled, blocked, managed and modpack copies of each family) against a fake Modrinth with good, failing and dead builds and the offline cache |
| modMigrate | ✅ done | 5 seeds: SHA-1 lookups (current/update/missing/unknown, loader and resource-pack splits, failed and dropped lookups; POST bodies identical), downloads with checksum checks, old-jar removal unless kept |
| modDownload | ✅ done | 5 seeds: version picks, dependency trees (by version id, cycles, past the depth limit, missing), failed/dead downloads, placing without resurrecting disabled/blocked jars, retiring older copies, finding mods by Fabric id |
| gameFont | ✅ done | 5 seeds: every font over random options.txt files (CRLF, BOM, `$` in pack names, broken lines), saved choices of every shape, installed/missing Windows fonts, broken pack folders |
| modpacks | ✅ done | 5 seeds: .mrpack, CurseForge, Prism/MultiMC and plain zips against a fake Modrinth / CurseForge API / CDN (mirrors, SHA-1 fallback, dropped connections, unsafe paths, nested manifests, other loaders) |
| servers (+ NBT reader) | ✅ done | 5 seeds: servers.dat in big/little endian, gzipped, truncated and patched, odd field types (longs, numbers, lists), vanilla fallback, adding servers; status pings against fake Minecraft servers (good, split packets, wrong id, bad JSON, cut short, refused, bad ports) with the handshake echoed back |
| javaRuntime | ✅ done | 5 seeds: required Java per version, finding Java in runtime folders and Program Files JDKs (numeric name order), Mojang runtime installs from a fake manifest (bad checksum, missing link, no javaw, redirects, dropped connection, files already there), Temurin 25 updates (fresh/stale/broken markers, lookup failures, bad checksum, archives without Java), progress events |
| performance (files and arguments) | ✅ done | 5 seeds: FPS Boost settings (load, save scripts, parking mods / applying video options when toggled), JVM argument merging, heap sizing, game environment, options.txt and Sodium tweaks over odd files (CRLF, lone CR, repeated keys, BOM, JSON of every shape, already-tuned files) |
| shaders | ✅ done | 5 seeds: Shaders tab (zip and folder packs, turning one on via iris.properties, adding and downloading packs), Iris keybinds, Fabric version ranges, and the launch step picking / downloading / upgrading a matching Iris and Sodium against a fake Modrinth (betas, `breaks`, wrong ids, cached jars, disabled and wrong-version copies, failures) |
| skindex | ✅ done | 5 seeds × 1500: list/search URLs, "more pages" detection, skin parsing over generated pages (case variants, the 400-unit gap edge with emoji, alt text before/after the tag end, duplicates, entities, odd paths), search with a fake fetch |
| skinmcCapes | ✅ done | 5 seeds × 1500: list URLs, "more pages", the Cloudflare check, cape parsing (card/render pairs that must share an id, the 1200-unit gap edge, title links, both fallbacks), search with a fake fetch |
| cosmetics | ✅ done | 5 seeds: the skins/capes library over library.json files of every shape (missing files, same picture saved twice, favorites, the 120-item trim, the built-in cape), imports from disk, data URLs, https URLs (allowed/blocked hosts, redirects, failures) and Modrinth (PNGs, zips of textures), favorites, renames, removal |
| totem | 🟡 done except sound conversion | 5 seeds: Totems page state, textures from PNGs / skins / resource packs (zip, folder, .zip.disabled, animated strips) / URLs, the X totem following the accent, clearing, pop sounds (built-in, saved, legacy custom_pop.ogg, clip requests, removing one), the launch step. ffmpeg conversion isn't covered: this machine has no ffmpeg (see below) |
| videoModBridge | ✅ done | 5 seeds of scripted fake-mod sessions over a real socket: handshake (right/wrong token), JSON / raw / oversized packets, a new game replacing the old connection, messages and frames (full, dirty rects, clamped and out-of-range) with the server's events. Frame skipping when the mod is 8 MB behind isn't covered |
| capeProviderInject | ✅ done | 5 seeds: Cape Provider's config.json over existing configs of every shape, installing Cape Provider + Fabric API against a fake Modrinth (existing/disabled jars, 1.21.x fallbacks, missing builds) |
| screenshots (list) | ✅ done | 5 seeds: the gallery list (Minecraft-named shots dated in local time incl. a DST gap and overlap in Pacific time, rolled-over fields, other images by mtime) and resolving a picked name. Serving, opening and watching are app work |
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
5. **gameFont had the same `$` replacement bug** on the `incompatibleResourcePacks` line.
6. **A dropped connection hung a modpack install forever** and left half a jar at the final
   path, which the next install skipped as already downloaded. Modpack downloads now go to
   `.part`, fail on a dropped connection, and are renamed when complete.
7. **A CurseForge file name could write outside the game folder.** The name comes from a
   third-party API (`..\..\x.bat` was joined as-is); only its last part is used now.
8. **A server address with a bad port made the ping throw** (`host:99999`, `host:1.5`).
   `pingServerStatus` / `measureServerLatency` rejected instead of answering null, so adding
   such a server failed with an error, and one saved in servers.dat left an unhandled rejection
   in the Play tab's background icon refresh. They now answer null.
9. **A dropped connection hung the Java download forever** (same shape as the modpack bug:
   the response was piped with no handling for a cut connection). It now fails with "aborted".
10. **A dropped connection hung a skin/cape import forever** (cosmetics' `downloadBuffer`
    waited for an `end` that never comes). It now fails with "aborted".
11. **totem and discs had the gameFont `# Rust + GPUI port

The Electron app keeps shipping while this is built. A module is **done** only when the
parity harness shows the Rust port behaving exactly like the Node original: same return
values, same files on disk, same HTTP requests, across several random seeds. "It compiles"
and "the unit tests pass" don't count.

```powershell
node rust/parity/run.cjs                          # every ported module
node rust/parity/run.cjs httpGet --seed 7         # one module, replay a seed
node rust/parity/live-modrinth.cjs                # real Modrinth: byte-identical jars
node rust/parity/coverage.cjs                     # which paths the random cases reach
node rust/parity/cache-check.cjs                  # Node and Rust share the jar cache file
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
| `parity/lib/mockServer.cjs` | Local server that stalls, cuts connections, loops redirects, fakes Modrinth (versions, projects, search, hash lookups, jar downloads) |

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
| privacy | ✅ done | 5 seeds: privacy.json of every shape, odd patches, no-Electron-app case |
| appearance | ✅ done | 5 seeds: odd scales/colours/unknown keys; accent palette checked against the renderer snippet's CSS variables for random colours |
| capeGallery | ✅ done | 5 seeds: missing files, odd fields, page/limit edge values; sort uses ICU collation like `localeCompare` |
| elytraBake (+ PNG reader/writer) | ✅ done | 5 seeds: PNG reader on odd/broken files (colour types, filters, palettes, short data, bad zlib, masked chunk names); elytra baking on many cape sizes and the designed-elytra marker |
| xTotem | ✅ done | 5 seeds of accent colours; every frame pixel-identical (trig via `libm`, fdlibm like V8) |
| totemTexture | ✅ done | 5 seeds: classic/slim/legacy skins, sprites, big pictures, broken files; shipped, missing and odd templates |
| hudBridgeInject | ✅ done | 5 seeds of install scripts across MC versions/loaders, bundled/26.3/dev jars, newer/older/locked jars in mods; HUD JSON bridges on a fake clock |
| modSanitize | ✅ done | 5 seeds (9000 cases): range/filename judges, fabric.mod.json reading incl. nested jars, whole mods folders sanitized; `cache-check.cjs` confirms each side reads the jar cache file the other wrote |
| perfMods | ✅ done | 5 seeds: FPS Boost on/off over random mods folders (wrong-version, disabled, blocked, managed and modpack copies of each family) against a fake Modrinth with good, failing and dead builds and the offline cache |
| modMigrate | ✅ done | 5 seeds: SHA-1 lookups (current/update/missing/unknown, loader and resource-pack splits, failed and dropped lookups; POST bodies identical), downloads with checksum checks, old-jar removal unless kept |
| modDownload | ✅ done | 5 seeds: version picks, dependency trees (by version id, cycles, past the depth limit, missing), failed/dead downloads, placing without resurrecting disabled/blocked jars, retiring older copies, finding mods by Fabric id |
| gameFont | ✅ done | 5 seeds: every font over random options.txt files (CRLF, BOM, `$` in pack names, broken lines), saved choices of every shape, installed/missing Windows fonts, broken pack folders |
| modpacks | ✅ done | 5 seeds: .mrpack, CurseForge, Prism/MultiMC and plain zips against a fake Modrinth / CurseForge API / CDN (mirrors, SHA-1 fallback, dropped connections, unsafe paths, nested manifests, other loaders) |
| servers (+ NBT reader) | ✅ done | 5 seeds: servers.dat in big/little endian, gzipped, truncated and patched, odd field types (longs, numbers, lists), vanilla fallback, adding servers; status pings against fake Minecraft servers (good, split packets, wrong id, bad JSON, cut short, refused, bad ports) with the handshake echoed back |
| javaRuntime | ✅ done | 5 seeds: required Java per version, finding Java in runtime folders and Program Files JDKs (numeric name order), Mojang runtime installs from a fake manifest (bad checksum, missing link, no javaw, redirects, dropped connection, files already there), Temurin 25 updates (fresh/stale/broken markers, lookup failures, bad checksum, archives without Java), progress events |
| performance (files and arguments) | ✅ done | 5 seeds: FPS Boost settings (load, save scripts, parking mods / applying video options when toggled), JVM argument merging, heap sizing, game environment, options.txt and Sodium tweaks over odd files (CRLF, lone CR, repeated keys, BOM, JSON of every shape, already-tuned files) |
| shaders | ✅ done | 5 seeds: Shaders tab (zip and folder packs, turning one on via iris.properties, adding and downloading packs), Iris keybinds, Fabric version ranges, and the launch step picking / downloading / upgrading a matching Iris and Sodium against a fake Modrinth (betas, `breaks`, wrong ids, cached jars, disabled and wrong-version copies, failures) |
| skindex | ✅ done | 5 seeds × 1500: list/search URLs, "more pages" detection, skin parsing over generated pages (case variants, the 400-unit gap edge with emoji, alt text before/after the tag end, duplicates, entities, odd paths), search with a fake fetch |
| skinmcCapes | ✅ done | 5 seeds × 1500: list URLs, "more pages", the Cloudflare check, cape parsing (card/render pairs that must share an id, the 1200-unit gap edge, title links, both fallbacks), search with a fake fetch |
| cosmetics | ✅ done | 5 seeds: the skins/capes library over library.json files of every shape (missing files, same picture saved twice, favorites, the 120-item trim, the built-in cape), imports from disk, data URLs, https URLs (allowed/blocked hosts, redirects, failures) and Modrinth (PNGs, zips of textures), favorites, renames, removal |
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
5. **gameFont had the same `$` replacement bug** on the `incompatibleResourcePacks` line.
6. **A dropped connection hung a modpack install forever** and left half a jar at the final
   path, which the next install skipped as already downloaded. Modpack downloads now go to
   `.part`, fail on a dropped connection, and are renamed when complete.
7. **A CurseForge file name could write outside the game folder.** The name comes from a
   third-party API (`..\..\x.bat` was joined as-is); only its last part is used now.
8. **A server address with a bad port made the ping throw** (`host:99999`, `host:1.5`).
   `pingServerStatus` / `measureServerLatency` rejected instead of answering null, so adding
   such a server failed with an error, and one saved in servers.dat left an unhandled rejection
   in the Play tab's background icon refresh. They now answer null.
9. **A dropped connection hung the Java download forever** (same shape as the modpack bug:
 bug** on the `incompatibleResourcePacks` line.

**Needs your OK: the packaged app has no ffmpeg.** `node_modules/ffmpeg-static` is installed but
its `ffmpeg.exe` was never downloaded (the package's install step didn't run), and the last build
(`build/win-unpacked`, Nov 25) ships the package without it. Unless a player has ffmpeg
installed, custom totem sounds that aren't .ogg and music discs can't be converted. Fix: run
ffmpeg-static's installer again (it downloads ffmpeg), rebuild, and check the binary is in
`app.asar.unpacked`.

Found, not fixed yet: cosmetics' `updateCosmetic` / `removeCosmetic` failures come back with
`ok: true`: `{ ok: false, message, ...listCosmetics(app) }` lets the list's `ok: true` win. Renaming
a missing item or removing the built-in cape says "success" to the UI (SkinsView uses `removed.ok`
to pick which library to show). The port keeps it; fixing it changes that UI path.

Found, not fixed yet: cosmetics' `importFromUrl` blocks local and private hosts on the URL it
is given, then follows redirects to any host (http, 127.0.0.1, LAN). Only a PNG is ever kept, so
the exposure is small, but the check doesn't hold after a redirect. `[::1]` isn't blocked either
(URL's hostname has the brackets).

Found, not fixed yet: FPS Boost's `pinLauncher` setting is saved but never read back
(`loadSettings` rebuilds the settings without it), so turning it off would only last until the
next load. The UI has no toggle for it today; the port keeps the behaviour.

Found, not fixed yet: the Puffy Pixel bitmap font's glyph rows aren't all 16 wide (rows 4 and
7 have 17, row 12 has 14, row 15 has 5). Minecraft wants equal rows, so it may not load in-game.

### Known, deliberate differences

Files X Client writes itself, in shapes it never writes, aren't fuzzed: a playtime.json whose
`profiles` is an array or whose rows aren't objects, a profile named `__proto__`. Node does
odd things there (writes into `Object.prototype`); the Rust port starts a fresh row instead.

- PNGs the Rust side writes are compressed differently, so they're compared by chunk CRCs and
  decoded pixels, not bytes. Images over 2^26 pixels are refused instead of allocated.
- `accentCssSnippet` (a JS string for Electron's renderer) becomes `accent_palette` (the values).
- capeGallery: gallery titles must be strings (Node throws otherwise, only sometimes).
- gameFont: the bundled pixel font's bitmap is used as shipped. Node re-bakes it with a canvas
  when the .ttf is newer (a build step); the Rust side doesn't, so cases always ship it baked.
- modpacks: downloads run six at a time on both sides, so requests and per-file log lines are
  compared as sorted lists. Two pack entries that write one file race on both sides, so cases
  don't list a file twice.
- servers: a server that closes the connection mid-answer gets null at once instead of after
  the timeout. Hand-made varint lengths that overflow to negative read sizes (prismarine-nbt
  then reads backwards) aren't fuzzed; the cases corrupt files by truncating and patching.
- javaRuntime: Node's runtime download has no idle limit; the Rust one gives up after 5
  minutes without data. Progress events compare as a sorted list without the file name (ten
  downloads run at once).
- shaders: moving a pack to the Recycle Bin and the file picker are OS/Electron calls and stay
  with the GPUI app. The harness reaches the IPC-only functions (list, add, download) by
  appending an export line to a test copy of the module; the shipping file is unchanged.
- skindex: the real site is fetched with curl.exe (browser headers), the fallback the Electron
  app uses when its own network stack fails; Electron's Chromium fetch has no Rust twin.
- totem/discs: ffmpeg's Ogg muxer writes a random stream serial each run, so .ogg files and
  sound previews compare with the serial and page checksums zeroed (`lib/ogg.cjs`); the audio
  must match byte for byte. Node's `fetch` sends `User-Agent: node`; the Rust port sends the same.
- totemTexture's dev-only `makePreviewTransparent` (rewrites assets in the repo) isn't ported.
- Transport errors are worded by each HTTP stack ("socket hang up", "connect ECONNREFUSED …" vs
  reqwest's text), so only the fact that one happened is compared. Status, offline, checksum and
  file errors are compared word for word.
- Where Node logs a caught error's text ("Video mod skipped: …"), only the fact that it failed
  is compared; thrown errors are compared as "threw".

### Checking the checks

`node rust/parity/coverage.cjs` counts which paths the random cases actually reach, so a PASS
can't come from every case taking the boring branch.

Each case file gets freshly loaded Node modules, like the fresh Rust process it is compared
with. Before the fourth batch, a module loaded by an earlier file kept that file's state and its
(closed) mock server address.

Modules that need the mock server can't be run by it directly: `PARITY_DUMP=<dir> node
rust/parity/run.cjs <module>` saves the Node results, and `coverage.cjs` then tallies those too.

It earned its keep in the third batch: test paths had lost their separator (`$DIRmods`), so
both sides were pointed at folders that didn't exist and agreed on "nothing there". The
coverage counts (no jar ever installed or disabled) showed it; `run.cjs` now refuses any
`$DIR` not followed by a separator.

A fresh seed (31337) found a real port difference late: Rust's \`fs::rename\` on Windows replaces
an empty folder, Node's (MoveFileEx) never does. A mods folder holding \`x.jar\` and
\`x.jar.DISABLED\` as folders made Rust "disable" what Node reports as locked. Every core rename
now goes through \`js::node_rename\` (folders are never replaced, a folder never replaces a file).

It happened again with javaRuntime: the fake manifests' download links still held a literal
`$HOST` (the mock served those files as stored bytes), so every install failed with "Invalid
URL" on both sides, and the two failures matched. The coverage tally (no install ever succeeding)
gave it away; the mock now fills in `$HOST` in every text file it serves.

## Order

Leaves first, so each port can be checked on its own before anything builds on it.

**Next:** discs (needs ffmpeg to be checked properly)

**Checked with you there:** discordPresence. A test would register a protocol handler in the
Windows registry (`discord-rpc`'s `register`) and talk to `discord-ipc-0`, which is the real
Discord whenever it runs.

**Windows helpers (checked live, not by fixtures):** psHost, winFocus, winInput, and
performance's process side (game priority, launcher CPU pinning, minimizing the window). The Rust
port calls Win32 directly instead of running a PowerShell host; checked by asking both for
the foreground window, process tree and window bounds on the same machine.

**Live socket:** videoOverlay (the bridge itself is done).

**Needs a Rust replacement for an npm package:**
- auth: `msmc` → Microsoft/Xbox/Minecraft sign-in flow
- launchGame: `minecraft-launcher-core` → version manifest, libraries, assets, natives, JVM args
- discordPresence: `discord-rpc` → Discord IPC pipe
- modMenu: `uiohook-napi` → global keyboard hook (windows crate)
- discs/totem: `ffmpeg-static` → keep shipping ffmpeg.exe and call it

**Last:** launchGame, gameCommands, recording, videoOverlay, modMenu, capeSync,
capeReview, skins, appUpdate, then main.cjs → the GPUI app and the React
views rebuilt as GPUI views, one screen at a time.

**Not ported:** preload.cjs, overlayPreload.cjs, videoOverlayPreload.cjs. They only bridge
Electron's renderer to Node; GPUI views call the core directly. stallWatch: a watchdog for the
Electron main thread (wraps IPC handlers, measures event-loop lag); the GPUI app needs its own
UI-thread watchdog rather than a port.
