# X Client

A Minecraft launcher for Windows. It signs in with your Microsoft account, installs Fabric,
and lets you grab mods, resource packs and shaders from Modrinth and CurseForge without
juggling folders. It also ships its own in-game mods: a HUD with a Right Shift menu of
toggleable modules, a custom title screen, and capes that other X Client players can see.

Download: https://exorcism.site/xclient (the app updates itself after that)

## Layout

| Path | What it is |
|------|------------|
| `src/` | Launcher UI (React + Vite) |
| `electron/` | Main process: sign-in, launching the game, mod downloads, capes, Discord presence |
| `mods/xclient-hud/` | In-game HUD and Right Shift menu (Fabric) |
| `mods/xclient-title/` | Title screen (Fabric) |
| `mods/xclient-video/` | In-game video player (Fabric, 1.21.11) |
| `mods/tung-sahur/` | Tung Tung Sahur mod |
| `site/xclient-worker/` | Cloudflare Worker for downloads and the cape server |
| `scripts/` | Release and one-off maintenance scripts |

## Running it

Needs Node 20+.

```
npm install
npm run electron:dev
```

Building the exe:

```
npm run build
npx electron-builder --win --config.npmRebuild=false
```

The Fabric mods build with `node build.cjs` from their own folder. Set `XCLIENT_MC=26.3`
to build the 26.3 variant; files under `src/mc26.3/` replace the ones at the same path.

## License

GPL-3.0-only, see [LICENSE](LICENSE). Third-party credits are in [NOTICE](NOTICE).
