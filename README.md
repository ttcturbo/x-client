<div align="center">

<img src="public/x-client-logo.png" alt="X Client" width="96" />

# X Client

**A Minecraft launcher for Windows, with its own HUD, cosmetics and mod browser built in.**

[![CI](https://github.com/ttcturbo/x-client/actions/workflows/ci.yml/badge.svg)](https://github.com/ttcturbo/x-client/actions/workflows/ci.yml)
[![License: GPL-3.0-only](https://img.shields.io/badge/license-GPL--3.0--only-blue.svg)](LICENSE)
![Platform: Windows](https://img.shields.io/badge/platform-Windows%2010%2F11-informational)

[Download](https://exorcism.site/xclient) · [Report a bug](https://github.com/ttcturbo/x-client/issues/new/choose) · [Contributing](CONTRIBUTING.md)

</div>

---

X Client signs in with your Microsoft account, installs Fabric and the right Java for you, and lets
you add mods, resource packs and shaders from Modrinth and CurseForge without moving files around.
It also ships its own Fabric mods: a HUD with a **Right Shift** menu of modules you can switch on and
off, a custom title screen, and capes that other X Client players can see.

> X Client is not an official Minecraft product. It is not approved by or associated with Mojang or Microsoft.

## Features

**Launcher**
- Microsoft sign-in with several accounts. Tokens are refreshed and stored on your PC only.
- One-click Fabric install for each Minecraft version, plus automatic Java (Adoptium) downloads.
- Search and install mods, modpacks, resource packs and shaders from Modrinth and CurseForge. It warns you about mods that clash.
- A skin manager with a 3D preview, a cape gallery, a totem designer and custom music discs.
- Screenshots, in-game recording (ffmpeg), playtime tracking, a server list and Discord Rich Presence. Discord is off by default.
- An optional "FPS Boost" that raises the game's process priority and moves the launcher onto quiet CPU cores.
- A portable `.exe` that updates itself. Every update is checked against its SHA-256 before install.

**In-game (Fabric mods, Right Shift menu)**
- HUD modules: FPS, ping, coordinates, direction, compass, clock, memory, armor, potions, keystrokes and session time.
- Visuals: custom crosshair, zoom, free look, fullbright, motion blur, clear water, no fog, low fire, a particle limiter, hitbox colours and stretched resolution.
- Utility: toggle sprint, waypoints and death waypoints, chat timestamps and key sounds, and auto-reconnect.
- PvP: client-side Crystal and Anchor optimizers. Nothing extra is sent to the server and there is no fast-place or miss-delay change. See [`PvpOptimizer.java`](mods/xclient-hud/src/main/java/com/xclienthud/PvpOptimizer.java).
- Drag-to-place HUD editor, custom fonts and a custom title screen.

> [!IMPORTANT]
> X Client tells servers its real brand (`xclient`). It does not pretend to be vanilla. Some servers do
> not allow modules like free look, fullbright or zoom. Read a server's rules before you join, and
> turn off anything it bans.

## Supported versions

| Minecraft | Loader | Notes |
|-----------|--------|-------|
| 26.2 | Fabric | Default build of the HUD and title mods |
| 26.3 | Fabric | Built with `XCLIENT_MC=26.3` (see below) |
| 1.21.11 | Fabric | In-game video player mod |

Only Windows 10 and 11 (x64) are supported. The launcher uses Windows APIs for input hooks, window focus and process priority.

## Privacy and network use

Everything is local unless you turn it on. **Local-only mode is on by default.** In local-only mode, Discord
activity and the "online with X Client" presence stay off.

| Service | When | What is sent |
|---------|------|--------------|
| Microsoft, Xbox Live, Mojang | Sign-in, launch, skin changes | Your account tokens, which go only to those services |
| Modrinth, CurseForge (`api.curse.tools`) | Browsing and installing content | Search queries and project IDs |
| Fabric meta, Mojang piston, Adoptium | Installing versions and Java | Version numbers |
| `exorcism.site/xclient` | Update checks, cape gallery, and presence (only if you turn sharing on) | Your app version. With sharing on: your Minecraft UUID and a random install key |
| `exorcism.site/xclient/api/capes` | Only when you upload a custom cape | Your cape PNG and username. Mojang signs the request, and your token never reaches this server |
| `paste.rs` / `pastes.dev` | Only when you copy a profile share code | Your mod list (no account data) |
| `mc-heads.net`, `skinmc.net`, `minecraftskins.com` | Skin and cape browsing | Usernames and search queries |

Shared launch logs hide `--accessToken`, `--xuid` and `--clientId`. The server code for the cape and update
service is in [`site/xclient-worker`](site/xclient-worker), so you can check it or host your own (see [Configuration](#configuration)).

## Building from source

**You need:** Windows 10/11 x64, [Node.js](https://nodejs.org) 20 or newer, and Git.
The Fabric mods also need a JDK 21+ and a Minecraft install. Launch the game once from X Client and it downloads both.

```powershell
git clone https://github.com/ttcturbo/x-client.git
cd x-client
npm install
npm run electron:dev
```

| Command | What it does |
|---------|--------------|
| `npm run electron:dev` | Vite dev server and Electron with hot reload |
| `npm run lint` | `oxlint` |
| `npm run build` | Bakes the pixel font, type-checks, and builds the UI into `dist/` |
| `npm run dist` | Builds the portable `build/X-Client.exe` |

> [!TIP]
> If the repo is inside OneDrive, packaging can fail on locked files. Send the output somewhere else, and skip the native rebuild:
> `npx electron-builder --win --config.npmRebuild=false --config.directories.output=%TEMP%\xclient-build`

### Fabric mods

The HUD and title mods build without Gradle. `build.cjs` runs `javac` against the Minecraft jar and
libraries in `%APPDATA%\.xclient`, then writes the jar to `electron/assets/mods/`. The launcher ships the jar from there.
The video mod's `build.cjs` uses Gradle instead. It reads `XCLIENT_GRADLE`, or downloads Gradle to `%LOCALAPPDATA%\xclient-build`.

```powershell
node mods/xclient-hud/build.cjs
node mods/xclient-title/build.cjs
node mods/xclient-video/build.cjs
$env:XCLIENT_MC = "26.3"; node mods/xclient-hud/build.cjs   # 26.3 variant
```

Files under `src/mc26.3/` replace the file at the same path in `src/main/` for the 26.3 build.
`mods/tung-sahur` is a normal Gradle project (`./gradlew build`).

### Configuration

These environment variables point the launcher at your own services when you develop or self-host:

| Variable | Default |
|----------|---------|
| `XCLIENT_UPDATE_FEED` | `https://exorcism.site/xclient/latest.json` |
| `XCLIENT_CAPE_API` | `https://exorcism.site/xclient` |
| `XCLIENT_PRESENCE_API` | `https://exorcism.site/xclient/presence` |
| `XCLIENT_MODRINTH_API` | `https://api.modrinth.com` |
| `XCLIENT_DISCORD_CLIENT_ID` | X Client's Discord application |
| `XCLIENT_MC` | `26.2` (mod build target) |
| `XCLIENT_GRADLE` | Gradle home for the video mod build |

## Project layout

| Path | What it is |
|------|------------|
| `src/` | Launcher UI (React 19, Vite, TypeScript) |
| `electron/` | Main process: sign-in, launching, downloads, capes, overlays, updater |
| `electron/assets/mods/` | Prebuilt X Client mod jars that ship with the launcher (built from `mods/`) |
| `mods/xclient-hud/` | In-game HUD and Right Shift menu (Fabric) |
| `mods/xclient-title/` | Title screen (Fabric) |
| `mods/xclient-video/` | In-game video player (Fabric, 1.21.11) |
| `mods/tung-sahur/` | Tung Tung Sahur kill-effect mod (Gradle, several versions) |
| `site/xclient-worker/` | Cloudflare Worker for downloads, capes and presence |
| `rust/` | Work-in-progress Rust + GPUI port with a Node-parity test harness ([PORT.md](rust/PORT.md)) |
| `scripts/` | Release script and one-off maintenance tools |

## Contributing

Bug reports and pull requests are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) first.
Please report security problems privately as described in [SECURITY.md](SECURITY.md).

## License

X Client is free software under the [GNU General Public License v3.0 only](LICENSE).
Third-party assets and credits are listed in [NOTICE](NOTICE).

Minecraft is a trademark of Mojang AB. This project is not affiliated with Mojang or Microsoft.
