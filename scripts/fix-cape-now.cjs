const fs = require('fs');
const path = require('path');
const https = require('https');
const {
  wearCustomCape,
  capeProviderUriTemplate,
} = require('../electron/capeSync.cjs');

const app = { getPath: (k) => (k === 'appData' ? process.env.APPDATA : '') };
const gameDir = path.join(process.env.APPDATA, '.xclient');
const state = JSON.parse(
  fs.readFileSync(path.join(gameDir, 'cape-sync.json'), 'utf8'),
);
// Your Minecraft UUID: pass it in (node scripts/fix-cape-now.cjs <uuid>) or it is read from the cape state.
const uuid = process.argv[2] || state.uuid || '';
if (!uuid) {
  console.error('usage: node scripts/fix-cape-now.cjs <minecraft-uuid>');
  process.exit(1);
}

(async () => {
  console.log('template', capeProviderUriTemplate());
  const r = await wearCustomCape(app, {
    uuid,
    filePath: state.activeFilePath,
    capeId: state.activeCapeId,
    title: state.title,
    gameDir,
  });
  console.log(r);

  const cfgPath = path.join(gameDir, 'config', 'cape-provider', 'config.json');
  const cfg = JSON.parse(fs.readFileSync(cfgPath, 'utf8'));
  cfg.remoteCustomProviders = (cfg.remoteCustomProviders || []).filter((p) => p.id !== 'xclient');
  cfg.remoteCustomProviders.unshift({
    id: 'xclient',
    name: 'X Client',
    uriTemplate: capeProviderUriTemplate(),
  });
  const rest = (cfg.activeProviderIds || []).filter(
    (id) => id && id !== 'xclient' && id !== 'minecraft-capes',
  );
  cfg.activeProviderIds = ['xclient', ...rest, 'minecraft-capes'];
  cfg.onlyLoadForSelf = false;
  cfg.activateExternalProvidersOnInitialLoad = true;
  cfg.loadSimpleLocalProvidersFromFilesystem = true;
  fs.writeFileSync(cfgPath, JSON.stringify(cfg, null, 2));
  console.log(fs.readFileSync(cfgPath, 'utf8'));

  https
    .get(r.url, (res) => {
      console.log('GET', r.url, res.statusCode, res.headers['content-type']);
      process.exit(res.statusCode === 200 ? 0 : 1);
    })
    .on('error', (err) => {
      console.error(err);
      process.exit(1);
    });
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
