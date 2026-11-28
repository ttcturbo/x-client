/**
 * httpGet.cjs vs xclient_core::http, against the local mock server.
 * One random sequence of calls: the failure counter ("Modrinth offline" after two transport
 * failures) and the Cancel flag carry over between calls, so the sequence also tests that
 * state machine, not just single requests.
 */
const DEAD = 'http://127.0.0.1:1/x';

function errorClass(err) {
  if (['LAUNCH_CANCELLED', 'MODRINTH_OFFLINE', 'ETIMEDOUT'].includes(err?.code)) return err.code;
  const m = String(err?.message || err);
  if (/^(Request|Download) failed \(\d+\)$/.test(m) || m === 'Too many redirects') return m;
  if (err instanceof SyntaxError) return 'JSON_PARSE';
  return 'TRANSPORT';
}

const JSON_CALLS = [
  ['$HOST/json/ok'], ['$HOST/json/ok'], ['$HOST/json/status/404'], ['$HOST/json/status/500'],
  ['$HOST/json/bad'], ['$HOST/json/empty'], ['$HOST/json/bom'], ['$HOST/json/redirect'],
  ['$HOST/json/echo', { headers: { 'X-Test': 'yes', 'User-Agent': 'Custom/1' } }], ['$HOST/json/echo'],
  ['$HOST/json/slow/50', { timeoutMs: 600 }], ['$HOST/json/slow/900', { timeoutMs: 250 }],
  ['$HOST/json/hang-body', { timeoutMs: 250 }], ['$HOST/json/reset'], [DEAD],
];

const DOWNLOADS = [
  '$HOST/dl/file/5000', '$HOST/dl/file/5000', '$HOST/dl/chunked/3000', '$HOST/dl/redirect/3', '$HOST/dl/redirect/8',
  '$HOST/dl/redirect/9', '$HOST/dl/loop', '$HOST/dl/status/404', '$HOST/dl/cut/50000', '$HOST/dl/cut-chunked/50000',
  '$HOST/dl/stall-first', '$HOST/dl/stall-mid', '$HOST/dl/304', '$HOST/dl/3xx-noloc', DEAD,
];

module.exports = {
  name: 'httpGet',
  module: 'httpGet.cjs',
  mock: {},
  errorClass,
  node: {
    async cancelDuring(mod, [inner, innerArgs, ms]) {
      // Same order as the Rust side: start, wait, press Cancel, then see how the call ended.
      const p = mod[inner](...innerArgs).then((v) => ({ v }), (e) => ({ e }));
      await new Promise((r) => setTimeout(r, ms));
      mod.abortInflight();
      const { v, e } = await p;
      if (e) throw e;
      return v;
    },
  },
  cases(rng, count) {
    const out = [{ fn: 'resetNetState', args: [] }];
    const n = Math.max(60, Math.floor(count / 8));
    for (let i = 0; i < n; i++) {
      const r = rng.int(100);
      if (r < 12) out.push({ fn: 'resetNetState', args: [] });
      else if (r < 17) out.push({ fn: 'isModrinthOffline', args: [] });
      else if (r < 21) out.push({ fn: 'takeOfflineNotice', args: [] });
      else if (r < 23) out.push({ fn: 'abortInflight', args: [] });
      else if (r < 27) {
        const inner = rng.chance(0.5)
          ? ['requestJson', ['$HOST/json/slow/2000', { timeoutMs: 5000 }]]
          : ['downloadFile', ['$HOST/dl/stall-mid', '$DIR\\c.jar', { idleMs: 5000 }]];
        out.push({ fn: 'cancelDuring', args: [...inner, 150], fixture: { '.keep': '' } });
      } else if (r < 60) {
        out.push({ fn: 'requestJson', args: rng.pick(JSON_CALLS) });
      } else {
        // Sometimes a good file already sits at the destination (a cached jar being refreshed).
        const fixture = rng.chance(0.3) ? { 'out/f.jar': 'previous good jar' } : { '.keep': '' };
        const url = rng.pick(DOWNLOADS);
        const opts = /stall/.test(url) ? { idleMs: 250 } : rng.chance(0.2) ? { headers: { 'User-Agent': 'Custom/1' } } : {};
        out.push({ fn: 'downloadFile', args: [url, '$DIR\\out\\f.jar', opts], fixture });
      }
    }
    return out;
  },
};
