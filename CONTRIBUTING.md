# Contributing to X Client

Thanks for helping. This page covers how to get a change merged.

## Before you start

- **Bugs:** open an issue with the bug template. Attach `%APPDATA%\.xclient\logs\` if you can. Launch logs already hide session tokens, but check before you post.
- **Features:** open an issue first, so nobody builds something that won't be merged.
- **Security problems:** do not open a public issue. See [SECURITY.md](SECURITY.md).

## Setup

See [Building from source](README.md#building-from-source). In short:

```powershell
npm install
npm run electron:dev
```

## Pull requests

1. Branch off `master` and keep each PR to one change.
2. Run `npm run lint` and `npm run build` before you push. CI runs the same steps.
3. If you change a Fabric mod, bump its `version` in `fabric.mod.json`, rebuild the jar with `node mods/<mod>/build.cjs`
   and commit the new jar in `electron/assets/mods/`. Delete the old jar.
4. Add a test case to `rust/parity/cases/` when you change a module the Rust port already covers
   (`httpGet`, `modrinthJar`, `resourcePacks`).
5. Write in the PR what you changed and why, and how you tested it in game.

## Code style

- Electron main-process code is CommonJS (`.cjs`). The UI is TypeScript and React.
- Every IPC handler checks its input. Renderer windows keep `contextIsolation`, `sandbox` and `nodeIntegration: false`.
  Don't loosen these.
- Never log or upload Microsoft or Minecraft tokens.
- Gameplay features must be client-side only. We don't accept anything that gives an unfair advantage on servers:
  no reach, aim assist, auto-clicking, fast-place, x-ray or packet changes.

## License

You license your contributions under [GPL-3.0-only](LICENSE), the same license as the project.
