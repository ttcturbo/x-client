/**
 * Renders scripts/menu-icons/icons.cjs into the HUD mod's smooth icon atlas.
 * Run with Electron (it has a full browser to rasterize the SVGs):
 *   npx electron scripts/menu-icons/render.cjs
 */
const { app, BrowserWindow } = require('electron');
const fs = require('fs');
const path = require('path');
const { ICONS, ORDER, CELL, COLS } = require('./icons.cjs');

const OUT = path.join(__dirname, '..', '..', 'mods', 'xclient-hud', 'src', 'main', 'resources', 'assets', 'xclienthud', 'textures', 'gui', 'menu_icons_smooth.png');

app.whenReady().then(async () => {
  const rows = Math.ceil(ORDER.length / COLS);
  const win = new BrowserWindow({ show: false, webPreferences: { offscreen: true } });
  await win.loadURL('data:text/html,<html><body></body></html>');
  const svgs = ORDER.map((id) =>
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="${CELL}" height="${CELL}" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${ICONS[id]}</svg>`);
  const dataUrl = await win.webContents.executeJavaScript(`(async () => {
    const svgs = ${JSON.stringify(svgs)};
    const CELL = ${CELL}, COLS = ${COLS}, ROWS = ${rows};
    const c = document.createElement('canvas');
    c.width = CELL * COLS; c.height = CELL * ROWS;
    const g = c.getContext('2d');
    const pad = CELL * 0.08;
    for (let i = 0; i < svgs.length; i++) {
      const img = new Image();
      img.src = 'data:image/svg+xml;base64,' + btoa(svgs[i]);
      await img.decode();
      g.drawImage(img, (i % COLS) * CELL + pad, Math.floor(i / COLS) * CELL + pad, CELL - pad * 2, CELL - pad * 2);
    }
    return c.toDataURL('image/png');
  })()`);
  fs.writeFileSync(OUT, Buffer.from(dataUrl.split(',')[1], 'base64'));
  fs.writeFileSync(OUT + '.mcmeta', JSON.stringify({ texture: { blur: true, clamp: true } }, null, 2) + '\n');
  // The Java side reads the id order from this list.
  fs.writeFileSync(OUT.replace(/\.png$/, '.txt'), ORDER.join('\n') + '\n');
  console.log(`wrote ${OUT} (${ORDER.length} icons, ${COLS}x${rows} cells of ${CELL}px)`);
  app.quit();
});
