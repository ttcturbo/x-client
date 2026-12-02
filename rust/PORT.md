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
| `crates/xclient-app` | The native launcher (GPUI): shell and Play page so far |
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
| totem | ✅ done | 5 seeds: Totems page state, textures from PNGs / skins / resource packs (zip, folder, .zip.disabled, animated strips) / URLs, the X totem following the accent, clearing, pop sounds (built-in, saved, legacy custom_pop.ogg, clip requests, removing one), the launch step. Sounds go through the bundled ffmpeg on both sides: every seed probes, previews and loads a real 6 s WAV |
| discs | ✅ done | 5 seeds (305 cases each): Music Discs page state, songs from files and from YouTube (a fake yt-dlp whose URL picks private / removed / age-restricted / no audio / long; yt-dlp found in tools/, downloaded from a fake GitHub, or a corrupt download), jukebox (mono) vs ears (stereo) re-encodes through the bundled ffmpeg, re-encoding old tracks and fetching missing YouTube titles at launch, volumes, previews, clearing, the resource pack + per-world datapack (disc lengths and icons from client jars in versions/ or a Fabric dev setup), hand-edited discs.json (arrays where objects belong, strings as entries). A planted bug (jukebox encoded stereo) fails 29 cases |
| profileShareHost | ✅ done | 5 seeds (403 cases, 1150–1270 identical requests each): publishing to a fake paste.rs and pastes.dev (ids as text, links, Location headers, JSON key/id of every type, `null`, redirects followed / looping / without Location, resets, BOMs, broken UTF-8) and fetching a share back (texts that are or aren't X Client profiles by `JSON.parse`'s rules: duplicate keys, lone surrogates, 20 000-deep arrays). Planted bugs (profile truthiness, the `null` fallback) fail 29 cases |
| libraryExport | ✅ done | 5 seeds (284 cases): zipping the mods / resource packs library for export (stubbed save dialog: cancelled, no extension, `.ZIP`, missing parent folders, a read-only zip to replace, a folder in the way, a file in the way) or sharing (temp folder), over libraries with dot files, temp names, X Client's own jars, Unicode and case-sorted names, nested and empty folders, read-only files and file times from 1970 to 2108. Zips compare header by header (order, flags, method, DOS time, CRC, sizes, attributes, data); only the deflate bytes differ. Planted bugs (no sort; read-only ignored) fail 28 and 49 cases. The dialog, clipboard and Explorer stay with the app as callbacks |
| capeReview | ✅ done | 5 seeds (1064 cases, 5330–5600 identical requests each, Authorization headers included): scripts of submit / status / withdraw / state against a fake exorcism.site and a fake Mojang certificate service, each answering in every shape (serverIds that pass the regex only through `String()`, messages of every JSON type, redirects, resets, BOMs, 307s that keep the POST). Keys in every PEM form OpenSSL takes or refuses, certificate expiry strings around the 10-minute cache edge (ISO forms, local times, a clock between UTC and local midnight), every sign-in answer (stubbed: auth isn't ported), and saved state in every shape (earlier submissions, odd JSON values, integer keys, broken files, folders and files in the way). Planted bugs (cache edge, revoked resubmit, PEM trimming, date-only as local, local as UTC) all fail |
| capeSync | ✅ done | 5 seeds (747 cases, 2400–2850 identical requests each, PUT / DELETE and Supabase key headers included): wearing capes from every kind of file (PNGs of several sizes, two bytes that pass the PNG check but not the decoder, text, empty, folders, missing, non-string paths), player names given or from the account (stubbed) in every shape, titles and cape ids of every JSON type, every review answer, game folders and app data with files and folders in the way, Essential's config.toml (case, `\s` and `ſ` against `/i`, values that aren't true/false, broken UTF-8), clearing and re-wearing over cape-sync.json of every shape, withdrawing on clear. Presence: privacy on/off, the site and the legacy Supabase file answering in every shape (redirect loops past 8 / 20, a POST that fails then a PUT that works), upload keys from the environment, the app data file and a shipped file (empty, blank, folders, no room to copy), install keys of every length in UTF-16 units, the heartbeat timer's one log line and clearing on stop. Uploaded PNGs compare by pixels and each upload's signature must verify against the PNG sent (see Known differences). Planted bugs (no trim, status fallback, empty key file, install key length, redirect limit, replace all, account name trimmed) all fail |
| auth (+ msmc's sign-in chain) | ✅ done | 5 seeds (788 cases, 3570–3860 identical requests each): the real msmc against a fake Microsoft token endpoint, Xbox Live, XSTS, Minecraft login / profile / entitlements and the Xbox profile API, each answering in every shape (errors with and without status checks, XErr codes, missing claims, tokens whose payload is broken base64, broken UTF-8, `null` or not JSON, Game Pass entitlements, redirect loops, resets, BOMs), so every TypeError msmc can throw reaches the player word for word. Sign-in (Microsoft's window stubbed to a code or a closed window), refresh with the rotating token saved early, the saved-token check (live / dead / unknown), temporary failures inside and outside the token's life, two launches sharing one refresh, and the accounts file in every shape (legacy single-account files, `.bak` fallbacks, number-like ids that JS orders first, an `activeId` of `constructor`, folders and files in the way) through switch / remove / sign out. Planted bugs (client token default, skipped token check, token life ignored, rotated token not saved, bad activeId fallback, token bytes not masked, an unmapped XErr) all fail; one more (first key in insertion order) can't change anything, since every action re-reads the file in JS order |
| skins | ✅ done | 5 seeds: the skins page against a fake Mojang profile API (through the real sign-in above: saved token checked, refreshed, or cached and retried on 401), the public session server fallback (textures in every shape, Buffer.from of numbers and arrays), remembered capes merged by id and URL with `session-` ids replaced, the last confirmed skin, multipart uploads (boundary compared as a placeholder; file names, sizes, extensions, a folder named like a PNG), links, reset, equip / hide, and copying a player's skin by name through the cosmetics library. It found a cosmetics bug: a file in the way of `cosmetics\skins` now says ENOTDIR like Node |
| gameCommands | ✅ done | 5 seeds (238 cases): restart commands from the mod against a scripted launcher that records every call, on a virtual clock (the 45 s wait, the forced close, the 1.5 s pause): games that close now, later or never, relaunch answers of every shape (including rejections), rejoining servers given as any JSON value, last launches that are strings / arrays / missing, ignored commands (old, not newer, broken files, other actions, `ts` as a string), a second command during a restart answered "busy", another account's game (found again without a payload, still running), registering over an earlier command. The restart runs up to its first pause before `handle` returns, as a JS async call does |
| recording (file side) | ✅ done | 5 seeds (287 cases): the state file the game reads (any JSON, `??` vs `\|\|` fallbacks), mod commands adopted at start and polled after (actions in any case, `ts` as strings / booleans / missing → the file's mtime, the 8 s age edge, repeats), the overlay's button, save paths stamped in UTC, recordings written only inside the folder (`..`, a sibling with the same prefix, forward slashes, relative and drive-relative paths, files and folders in the way), capture sources sorted (Minecraft, X Client, then ICU order). Screen capture and IPC stay with the app |
| launchGame 1: game log (`game_log`) | ✅ done | 5 seeds: appending game output (CR/LF/CRLF splitting, blank lines mid-chunk vs trailing, guessed levels, hidden `--accessToken` / `--xuid` / `--clientId`, the 8000-line cap, numbers and arrays as text), Copy logs (latest.log with X Client and crash lines before it, the newest crash report after it unless already there, kill lines only), crash reports by mtime with the `since` slack, log tails (`slice(-0)` is everything), the progress payload, the extra-arguments and environment parsers. The random part of each entry id is masked |
| launchGame 2: library sync (`library_sync`) | ✅ done | 5 seeds against modDownload's fake Modrinth: libraries of every shape synced into the game folder (mod packs first with their Minecraft version, local / cached / downloaded / updated-for-this-version mods and packs, duplicate rows on and off, renamed downloads, dependency jars and the player's disabled ones, X Client's own jars left alone, Iris/Sodium kept for shader packs, packs selected in-game kept on, blocked and pending files), the "only enabled mods" pass with required dependencies kept, uninstalling (renamed jars found by Fabric id, slug or title; locked files queued), installing a resource pack, scanning, the managed manifest, loader choice |
| launchGame 3: Java and Fabric (`launch_env`) | ✅ done | 5 seeds: Java versions from paths, java/javaw found under JAVA_HOME, Mojang / X Client / Store runtimes and vendor folders (depth limit, a file named `bin`, missing env vars), PATH via `where` when nothing else turns up, the best Java for a version; the Fabric profile from a fake meta.fabricmc.net (stable / unstable / empty / odd answers, failures falling back to the newest local profile, a `versions` file in the way) and the official launcher's location. The fake java.exe files can't run, so `java -version` itself isn't exercised |
| launchGame 4: minecraft-launcher-core (`mclc`) | ✅ done | 5 seeds (55 cases): real launches of a fake Java (`fake_java.exe` records its arguments, folder and environment) against a fake Mojang: six versions (1.21.4, 26.3, 26.10, 1.16.5, 1.12.2 with legacy arguments and assets, 1.19.4) from nothing or already installed, Fabric profiles (their libraries over vanilla ones with the same name, their own game arguments under and over 11), natives zips, OS rules, a library without an artifact, 404s (the body still lands on disk), checksum-failing assets, log4j configs, quick play, wrappers, custom env and exit codes, memory edge cases, broken jsons, an unreachable manifest. Downloads go over one connection; Node still lists downloaded libraries in finishing order (a 404 settles on its headers), so classpaths compare as sets only when the launch downloaded something. "Cached …json" lines are written asynchronously in Node and left out. Planted bugs (memory reset, minArgs, asset index name, natives from 1.19, 404 bodies, clientid fallback, OS rules) all fail |
| launchGame 5: the running game (`game_session`) | ✅ done | 5 seeds (149 cases) on a virtual clock with every outside effect recorded (liveness checks, taskkill, PowerShell searches, FPS Boost priority / cores / minimize, presence, mod menu, Discord, window messages, log lines, in order): games exiting normally, with codes, crashing (crash reports old and new, incompatible-mod tails), closed, noticed gone by the 2 s watch; the FPS Boost priority on the "loaded" line or the 90 s fallback; the official launcher until its Java appears (or a second account's pid); cancelling; leftover games in the folder; other accounts' games (listing, routing a Play press, closing one, ending, adopting them from `running-games.json` after a restart, their own mods folder, heap from free RAM); hooks; playtime. JS microtask timing is kept (a found pid is handled after the step that asked). Planted bugs (crash report ignored, unpin with a second game, leftover check, routing, heap clamp, playtime text, hook kept) fail; "closed on purpose ignored" can't change anything, since every on-purpose close reports exit code 0 |
| launchGame 6: the launch (`launch_flow`) | ✅ done | 5 seeds (265 cases) on a paused clock, every step behind `LaunchDeps` (the real one comes with the GPUI app) and every call, progress line and log line recorded in order, plus when the Play button settles: success and every payload option (servers, Java args, env, wrapper, hooks), FPS Boost on/off (RAM, its mods, parked mods disabled, video settings), each step answering or throwing, shader packs keeping Iris/Sodium, mods appearing during the sync (vanilla → Fabric), sign-in failures, missing Java, Temurin, Fabric failing with and without mods, a leftover game, 14 ways minecraft-launcher-core answers (pid, none, rejected, hanging, late, early crash, cancelled) with and without the official launcher, cancelling at 15 steps, second-account games. Fix over the old Rust: a game whose Java started after the 8 s button timeout is now still tracked. Process exits arrive via `game_session::on_process_end`. Planted bugs all fail except two that can't change anything (a close after settling, a close in the same poll as the launch answer) |
| videoOverlay | ✅ done | 5 seeds (223 cases) on a paused clock: playing a URL over the game (window placement on the game's display, the mod's own player when connected, focus handed back), pending URLs, stop / dismiss, windows closed from outside, paint and drain messages, interactive / bounds / typing IPC, the mod disconnecting. Planted bugs all fail except three that can't change anything (dead code for leading slashes, a hide the closed handler already does, a pending URL that is always overwritten) |
| modMenu | ✅ done | 5 seeds (188 cases), every timer virtual and every host call recorded: settings files of every age and shape, the game starting / closing, focus coming and going, the hotkey (debounce, key repeat, launcher focused, Fabric HUD owning it), rebinding, all 30 live toggles, add-ons, crosshair, positions / scale / opacity, HUD profiles, Adjust, fonts, shaders, mods via the renderer, keystrokes / CPS / FPS, Fabric writing the shared file while the game runs. Fix over Node: the global key hook's listeners were added again on every game launch (each key counted twice on the second game); Node is fixed too. Kept as Node does it: a per-widget scale / opacity set while the game runs is reverted by the next merge from disk. Planted bugs all fail (one hangs the run, which counts) except a cache that only saves a `get_bounds` call |
| discordPresence | ✅ done | 5 seeds (120 cases) against a recorded `discord-rpc`: the setting file, Local-only privacy (the real privacy module), login working / failing / hanging, the 5 s retry, the 15 s heartbeat, the activity for the launcher and a game, Discord going away and coming back, enabling and disabling. The harness now gives Node's `require('electron').app` and `%APPDATA%` the test folder (an update before `start` read this PC's real files). The `discord-ipc-N` pipe client (`DiscordIpc`) replaces `discord-rpc`; it still needs a check with Discord running |
| shortcuts | ✅ done (unit tests) | Desktop / Start menu shortcuts and repointing them at a moved exe, behind a `LinkStore` (IShellLink comes with the GPUI app). Unit tests only: Electron's shell-link API can't run under plain Node |
| winFocus, winInput, fpsProbe, psHost (process side) | ✅ done (live check) | `win32` calls Win32 directly instead of a PowerShell host: foreground pid, the game's process tree, focusing it, sending Escape / a key, its main window bounds, and the FPS probe (screen samples, changes per second, smoothed). `rust/parity/live/win32.cjs` asks Node and Rust for the same things on this machine |
| appUpdate | ✅ done | 5 seeds (119 cases) against the mock server as the release site: a good release staged next to the exe (or in temp when its folder is gone) and installed on quit or Restart, absolute / relative / upper-case-checksum / big / chunked / cut-off downloads, feeds that aren't newer or are missing fields, failing feeds (status, unreachable, BOM, ~50 kinds of broken JSON), bad releases (checksums missing, short, long, non-hex, wrong; 404 / 503 files; invalid links), not the packaged build, PowerShell failing, 324 version pairs. Broken feeds show V8's exact `JSON.parse` message, now in `v8_json` for any port. The mock server logs Cache-Control too (all 20 modules using it still pass). Planted bugs all fail except ones that can't change anything and one hidden on purpose: how often progress is reported depends on chunk sizes, so the harness blurs it (unit-tested instead) |
| videoModBridge | ✅ done | 5 seeds of scripted fake-mod sessions over a real socket: handshake (right/wrong token), JSON / raw / oversized packets, a new game replacing the old connection, messages and frames (full, dirty rects, clamped and out-of-range) with the server's events. Frame skipping when the mod is 8 MB behind isn't covered |
| capeProviderInject | ✅ done | 5 seeds: Cape Provider's config.json over existing configs of every shape, installing Cape Provider + Fabric API against a fake Modrinth (existing/disabled jars, 1.21.x fallbacks, missing builds) |
| screenshots (list) | ✅ done | 5 seeds: the gallery list (Minecraft-named shots dated in local time incl. a DST gap and overlap in Pacific time, rolled-over fields, other images by mtime) and resolving a picked name. Serving, opening and watching are app work |
| GPUI shell | 🟡 started | The launcher window on xclient-core: custom title bar (native drag / minimise / maximise / close), sidebar with every page, profile / MC / loader bar with a working profile switcher (saved to launcher-state.json like the React app), status bar. **Play page**: hero, playtime, server list, session summary, all read from the real files (`--smoke` on a copy of this PC's data matched Node: profile, version, 25 mods, 2 resource packs, 19 servers). **Sign-in**: Microsoft's page in a WebView2 window (a helper process, `--ms-login`), the redirect's code into `auth::login_with_microsoft`; sign out. **Play**: the payload React builds, account routing (second accounts), `launch_flow` with real `LaunchDeps` (each step the ported module) and a real `game_session::Host` (process checks and the PowerShell lookups from Node, game priority, presence, minimizing), launch overlay with progress and Cancel, Close game. **Logs**: the game log in a virtualized list (8000 kept, last 1500 drawn), local times, Kill logs / Errors only filters (React's rules, remembered in native-ui.json since localStorage is Electron's), auto-scroll that lets go when you scroll up, Copy (latest.log + crash report via game_log::copy_logs, or the filtered lines), Clear, the crash banner. Long lines are cut with an ellipsis instead of wrapping (Copy has them whole). Its own log: launcher-native-<time>.log. **My Mods**: the active profile's mods with useLibrary's rules on launcher-state.json (owned items, Enable/Disable across rows for the same file, Remove kept while another profile owns it, else the files go via library_sync), Add files (.jar picker), Modrinth update check per version (mod_migrate) with Update and Update all (keepPaths for other profiles' versions). The startup disk scan that claims files found in .xclient is in (library::claim_disk_items). **Mod Packs / Resource Packs**: Add files, Enable/Disable, Remove; resource packs are copied into the game's resourcepacks folder and get the update bar; mod packs are saved and installed (modpacks::install_modpack) and switch the profile to the pack's Minecraft version and loader. **About**: the same text. **Shaders**: installed packs (active marked, pick / Off / Remove to the Recycle Bin), Install Iris, Add packs, Open folder, Modrinth search (300 ms debounce) with Download / Use; a small text input (input.rs: typing, caret, arrows, Ctrl+A/C/X/V, Enter, Esc) is what the search boxes use. No thumbnails yet (a letter instead). **Browse Mods**: source and category chips, the top bar search box (also filters My Mods and Resource Packs), curated CurseForge / Fabric entries (curated_mods.json, exported from curatedMods.ts) plus live Modrinth results 50 at a time, Install (useLibrary.installMod: the item joins the profile, Modrinth downloads it with its dependencies into the game's mods folder, or a resource pack into resourcepacks, and the library rows point at the files) and Installed. **Mod icons** are in on My Mods (downloaded once to a small PNG cache; a letter stands in until then or for formats the image crate lacks). The **mod detail window** (Modrinth description, text, loaders, versions, licence; click a card's title), the built-in **optimizer suggestions** (Turn on writes mod-menu.json) and the **missing-dependencies prompt** after a Browse download (with Install missing mods, through the core's install_missing_mods_by_ids) are in; screenshots in the detail window are only counted. The **Incompatible mods window** is in for launch/crash reports (what failed, suggested fixes, Copy report, Open logs, Disable these mods); its Install missing mods button installs the suggested mods. **Screenshots**: shots by day, finished months and years as folders with breadcrumbs, a lightbox (arrow keys, Esc, Show in folder, Open), Refresh / Open folder. The grid shows small cached JPEGs (%LOCALAPPDATA%\xclient-rs\thumbs, made in the background) because the real folder is 36 PNGs at ~3 MB each; only the lightbox decodes a full image. New shots appear within about 2 s: a background poll compares the folder's file count and newest change time and re-reads the list. **Totem/discs (first pass)**: the totem (X Client totem, a PNG or resource pack as the texture, reset), the pop sound (vanilla, built-in or saved sounds, a new file with a 3.42 s clip start picked by 1 s steps), the 22 discs (choose a song file, a YouTube link for the selected disc, Jukebox / Ears, Reset, Reset all). The **clip waveform** (ffmpeg peaks, click a bar to start the clip there) and a 16x16 **totem painter** (Draw one: pencil, eraser, fill, palette, hex) are in. **Play clip** plays the 3.42 s clip (ffmpeg to a wav, Windows SoundPlayer). Disc icons come from the game client jar. the Video HUD card is in (Totem/discs page, Play / Stop). Disc volume (0-200%, 10% steps on the selected disc) is in. The ffmpeg and yt-dlp steps need those tools and weren't run here. **Skins (first pass)**: your saved skins and capes with flat front / back previews cut from the PNG, Wear (skin upload; cape through wear_custom_cape), star, Remove (asks twice), Add skin / Add cape, the account's Mojang capes (Equip / Hide) and Reset skin. **Browse SkinDex** is in (search skins or capes on minecraftskins.com, previews, More, Save to your library; the live site answers a plain curl with 403 so it needs trying with the real fetch). **3D viewer** is in (a software renderer in skin3d.rs draws the skin's boxes, second layers and your cape from the PNG; drag to turn, Turn buttons, Auto-rotate, Cape on/off, 3D view on each card; old 64x32 skins are converted; frames are cached per angle). **Find player** looks a username up (Mojang) and offers the skin to Save, and your last **cape review** status shows on the page. **Recent** (the last 8 worn skins and capes, one click to wear again) is in. Modrinth has no skins to browse, so that source is left out. Wearing is remembered in native-ui.json. The real uploads need your account and weren't run. **Settings (partial)**: Profiles (switch, rename, New / Duplicate / Delete with the React rules), Java memory (2 to 16 GB chips), Custom launch arguments (Java args, env vars, pre-launch, wrapper, post-exit; saved to the profile 400 ms after typing), Game folder (Open) and Active profile details. Environment variables is a single line (semicolon separated) for now. **Privacy** (Local only, saved to privacy.json; turning it on rewrites the Cape Provider config) and the **24-hour clock** (appearance.json, shared with the Logs timestamps) are in, and Game folder now shows the real `.xclient`. **Java runtimes** is in (what this profile needs and whether it is ready, installed runtimes, Get Java 8 / 17 / 21 / 25 with an inline Download / Cancel instead of the browser confirm, and a progress bar; the actual download was not run here). **FPS Boost** is in (the five switches, saved by the core, which parks the performance mods or applies the video options at once; the same messages as the React page). **Microsoft accounts** is in (Sign in / Add account through the same window as the sidebar, Switch, Remove, with the core's messages; no avatar picture yet, an initial tile instead). **Share profile code** is in: Copy share code / Show code (publishes through the core to paste.rs or pastes.dev and names it XSH…) and Import a code (XSH… or old XCP1: codes become a new profile with a unique name); the React page's local cache of codes is left out, so Copy publishes again each time. **Crosshair** is in (on/off, 8 styles, colour, size/gap/thickness steppers, outline/dot/dynamic/F5 switches; written to mod-menu.json like the game reads it). **Startup and Shortcuts** are in (Start with Windows through the HKCU Run key; Desktop and Start menu shortcuts through the core's shortcuts rules with a WScript.Shell link store; they point at the running exe, and the start-time refresh that re-points old shortcuts waits for the cut-over so a dev build never takes over the Electron app's shortcuts). **Appearance** also has a custom hex accent, a rainbow accent (the colour cycles) and UI scale chips (the value is saved; the GPUI window cannot rescale itself). **Recording** is in as a Settings card: Minecraft's window or the desktop through ffmpeg gdigrab, an optional dshow microphone, mp4 files in .xclientecordings, Start / Stop, Refresh devices, Open recordings, and the game's start / stop commands (recording-command.json) through the core's watcher; it needs ffmpeg and was not run against a real game here. **In-game font** (game_font) is a Settings card too. The live **Crosshair preview** is in. **Discord activity** is in (Show on Discord switch, Local only blocks it, connects at start, shows in-game state; it runs the core's presence controller on the real Discord pipe). Tested: the launch path on an empty folder stops at sign-in with progress and log reaching the window; the sign-in window shows Microsoft's page. **Launcher core pinning** is in (FPS Boost: after the game loads, the launcher moves to the least-busy core at idle priority; undone when the game closes; it needs the game to run to be seen). The **3D character** stands in the Play hero (the worn skin from the software renderer). The Java download prompt is in (when Play needs a runtime the Play page asks first, and Play starts again by itself after the download; Discord in-game status is in too). Not yet: a real sign-in and launch run by hand, the in-game mod menu and the Video HUD (both are overlay windows the native app does not host), the mod menu and Video HUD hosts (`MenuHost` / `OverlayHost` need WebView2 overlay windows, an IPC bridge for the overlay pages and offscreen frames). `XCLIENT_APPDATA` points it at a copy of the data |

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
11. **totem and discs had the gameFont `$` replacement bug** on the `incompatibleResourcePacks` line.
12. **A corrupt yt-dlp.exe made "add from YouTube" throw.** Node's `spawn` throws on the spot
    (instead of emitting `error`) for a file that isn't a program, so discs' `runCmd` promise
    rejected, the IPC call failed with an unhandled error and the temp folder was left behind.
    `runCmd` now reports it as a failed run: "Could not download that YouTube audio".

**Fixed (Nov 29): the packaged app had no ffmpeg.** `ffmpeg-static`'s `ffmpeg.exe` had never
been downloaded, so builds shipped without it and totem sounds / music discs couldn't be
converted unless a player had ffmpeg installed. It is installed now (ffmpeg 6.1.1), and the
rebuilt `build/X-Client.exe` carries it in `app.asar.unpacked/node_modules/ffmpeg-static`.

Found, not fixed yet: cosmetics' `updateCosmetic` / `removeCosmetic` failures come back with
`ok: true`: `{ ok: false, message, ...listCosmetics(app) }` lets the list's `ok: true` win. Renaming
a missing item or removing the built-in cape says "success" to the UI (SkinsView uses `removed.ok`
to pick which library to show). The port keeps it; fixing it changes that UI path.

Found, not fixed yet: cosmetics' `importFromUrl` blocks local and private hosts on the URL it
is given, then follows redirects to any host (http, 127.0.0.1, LAN). Only a PNG is ever kept, so
the exposure is small, but the check doesn't hold after a redirect. `[::1]` isn't blocked either
(URL's hostname has the brackets).

Found, not fixed yet: exporting mods / resource packs to a name that is an existing folder
(`backup.zip\`) says "Exported N mods" and writes nothing: adm-zip's `writeFileTo` returns false
for a folder and `writeZip` ignores it. The port keeps it.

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
- discs: Node keeps the client jar's disc lengths and icons for the app's lifetime; the Rust port
  reads them on each call, so a jar replaced while the launcher runs shows up at once. A title
  cut at 80 characters through the middle of an emoji keeps the whole emoji (Node keeps half).
- profileShareHost: share texts are read with `js_json` (JSON.parse's rules: lone surrogates
  allowed, no depth limit) instead of serde_json. `String()` of a pastes.dev key nested deeper
  than 3119 arrays is a RangeError in Node 24 (caught, then the reply text is used); the port
  uses the same depth, but Electron's stack may allow a different one.
- libraryExport: adm-zip fills its error templates in place, so "There is a file in the way"
  names the first blocked path for the rest of the process; the port does the same. Cases use
  it once per run, since other modules share Node's copy of adm-zip.
- capeReview: `Date.parse` is ported for the ISO forms V8 reads (what Mojang sends); strings only
  V8's legacy parser reads ("Nov 30 2026", "123") are NaN in the port, so the certificate is
  fetched again instead of reused. Keys: RSA in PEM, as Mojang sends; an EC key, an encrypted
  PEM or key options given as an object are an error in the port (Node would sign). The saved
  state and server answers are read with serde_json, so lone surrogates, nesting past 128 and
  numbers past 1e308 make them unreadable (Node reads them); the state spreads a string by
  characters, not UTF-16 units. Sign-in is a callback until auth is ported.
- auth: Microsoft's sign-in window is the app's (`get_code`). A JSON syntax error reads
  "<invalid JSON>" where Node gives V8's description. An account id of `__proto__` (JS would set
  the object's prototype) isn't modelled. msmc logs XSTS claims to the console; the port doesn't.
- skins: undici's multipart boundary is random on both sides (the body around it is identical).
- capeSync: a worn cape is re-encoded after its elytra is baked, and Node's zlib (Chromium's
  fork) compresses differently from Rust's, so the PNG's bytes and SHA-256 differ (pixels are
  identical). The review sees a different hash for the same cape, so the first launch on the
  Rust app sends a worn cape for review once more. A `gameDir` that isn't a string is used as
  its `String()` (Node throws). Sign-in and the account's player name are callbacks until auth
  is ported; Node's `process.resourcesPath` / `__dirname` (a shipped `cape-upload.key`) are
  folders the app passes in.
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

A fresh seed (31337) found a real port difference late: Rust's `fs::rename` on Windows replaces
an empty folder, Node's (MoveFileEx) never does. A mods folder holding `x.jar` and
`x.jar.DISABLED` as folders made Rust "disable" what Node reports as locked. Every core rename
now goes through `js::node_rename` (folders are never replaced, a folder never replaces a file).

It happened again with javaRuntime: the fake manifests' download links still held a literal
`$HOST` (the mock served those files as stored bytes), so every install failed with "Invalid
URL" on both sides, and the two failures matched. The coverage tally (no install ever succeeding)
gave it away; the mock now fills in `$HOST` in every text file it serves.

totem's earlier passes were both sides lacking ffmpeg and agreeing on "Could not convert". With
ffmpeg installed, the Rust side's ffmpeg path had a lost backslash (`\f` read as a form feed),
and a "forget the active sound" case pointed at `customsc_abc.ogg` for the same reason; both are
fixed, and every seed now converts a real WAV.

discs' first run downloaded the real yt-dlp from GitHub on the Node side (discs.cjs had no
`via()` hook for the fake server). It now has one, and the two sides agree.

profileShareHost's first pass found undici's `text()` drops up to two leading BOMs (one itself,
one in its TextDecoder), not one; a three-BOM case and a half-BOM case now pin it down.

capeReview's first pass differed only in a file-in-the-way message: recursive `mkdir` says
EEXIST when the folder itself is a file and ENOTDIR when a parent is. A planted bug that read
dates without a time as local time passed at first: no expiry sat between UTC and local
midnight at the fixed clock. Cases now move the clock there (this machine is UTC−7 in
October; on a UTC machine the two can't be told apart).

auth's first full run had one case fail once: Rust reused a kept-alive connection the fake
server was closing, where node-fetch (no keep-alive) opens a new one per request. The port's
msmc client now does the same. JSON syntax errors are compared as "<invalid JSON>" on both
sides (the harness rewords V8's), since V8 words each one differently.

capeSync's first run differed only in the worn cape's bytes: Node's zlib is Chromium's fork,
which compresses differently from stock zlib or Rust's. Uploads are now compared by pixels,
and the harness checks each signature against the PNG it came with. A planted bug that let an
empty `cape-upload.key` fall through to the shipped key passed at first: no case had both.

libraryExport's first run differed only in the date in the default file name: `new Date()`
ignores the frozen `Date.now`, so that case file freezes the constructor too. A planted bug that
dropped the 2107 year wrap passed, rightly: shifting the date into 16 bits drops the same bits.

This file itself was damaged once the same way: a `` $` `` in a bug note was expanded by a JS
`replace`, pasting the top of the file into the middle of the list. Edits now go through tools
that write text as given.

## Order

Leaves first, so each port can be checked on its own before anything builds on it.

**Next:** the GPUI app, page by page: signing in and launching from Play first (auth and launch_flow behind real hosts), then Logs, My Mods, Browse Mods, and the rest. appUpdate was ported from the working copy of appUpdate.cjs with edits not yet committed; if it changes again, re-run its parity. Still to check by hand: the Discord pipe with Discord running, and the FPS probe on a running game.

minecraft-launcher-core crashes Node (unhandled `error` event) when told to start Java in a
working folder that doesn't exist, and throws inside request callbacks when the manifest is
broken or lacks the version; those can't be compared, and the port reports them as failed
launches instead. appUpdate waits for the uncommitted edits to
electron/appUpdate.cjs to land, so the port follows the version that ships. capeReview and
capeSync still take sign-in as callbacks; the app passes `auth::get_launch_auth` /
`auth::get_account_info`, and gameCommands takes launchGame's calls the same way until it's
ported.

**Checked with you there:** discordPresence. A test would register a protocol handler in the
Windows registry (`discord-rpc`'s `register`) and talk to `discord-ipc-0`, which is the real
Discord whenever it runs.

**Windows helpers (checked live, not by fixtures):** psHost, winFocus, winInput, fpsProbe
(frame sampling of the game window), shortcuts (Desktop / Start menu .lnk files), and
performance's process side (game priority, launcher CPU pinning, minimizing the window). The Rust
port calls Win32 directly instead of running a PowerShell host; checked by asking both for
the foreground window, process tree and window bounds on the same machine.

**Live socket:** videoOverlay (the bridge itself is done).

**Needs a Rust replacement for an npm package:**
- auth: `msmc` → Microsoft/Xbox/Minecraft sign-in flow
- launchGame: `minecraft-launcher-core` → version manifest, libraries, assets, natives, JVM args
- discordPresence: `discord-rpc` → Discord IPC pipe (done: `DiscordIpc`)
- modMenu: `uiohook-napi` → global keyboard hook (windows crate)
- discs/totem: `ffmpeg-static` → keep shipping ffmpeg.exe and call it

**Last:** main.cjs → the GPUI app and the React
views rebuilt as GPUI views, one screen at a time.

**Not ported:** preload.cjs, overlayPreload.cjs, videoOverlayPreload.cjs. They only bridge
Electron's renderer to Node; GPUI views call the core directly. stallWatch: a watchdog for the
Electron main thread (wraps IPC handlers, measures event-loop lag); the GPUI app needs its own
UI-thread watchdog rather than a port.

## Overlay helper (mod menu host)
`xclient-app --overlay-host` (overlay/helper.rs) owns transparent always-on-top WebView2 windows and global key/mouse hooks, speaking JSON lines on stdin/stdout. overlay/host.rs spawns it lazily when the game starts and implements the core `MenuHost`, so `ModMenu` runs unchanged. Not yet verified against a live game (kept off the user's running game); the Video HUD is hosted too: the helper opens the player page (served from http://xclient.localhost so YouTube gets a referrer), and for the in-game player keeps it as an invisible layered window whose pixels it grabs with PrintWindow, sends changed rectangles to the launcher, which forwards them over the core video bridge to the game mod; mouse/keys from the mod are replayed as DOM events. `xclient-app --overlay-selftest` checks the capture on a throwaway page (PASS here); not yet tried against the game or a real YouTube link.

## Cut-over
`node scripts/release.cjs` now builds and publishes the native launcher (the old Electron pipeline is `scripts/release-electron.cjs`; `--no-upload` builds `build\X-Client.exe` without publishing). The exe embeds `payload.zip` (electron/assets, electron/overlay, ffmpeg), unpacked once per build to `%LOCALAPPDATA%\xclient-rs\payload-<version>-<size>`; `build.rs` takes the version from package.json and embeds the icon. It is a GUI-subsystem exe (attaches to the parent console for `--smoke`, `--payload-check`, `--overlay-selftest`). Packaged builds check `exorcism.site/xclient/latest.json` 8 s after start and every 6 h (core `app_update`: staged next to the exe, SHA-256 checked, swapped in by a hidden PowerShell after exit) and re-point existing shortcuts at the running exe. The Electron/React sources stay in the tree (not deleted). Nothing was published from here.
Small gaps closed alongside: multi-line environment variables box, account faces, shader pack pictures (pack.png), the first three Modrinth screenshots in the mod detail window.
