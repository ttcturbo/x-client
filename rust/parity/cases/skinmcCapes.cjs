/**
 * skinmcCapes.cjs vs xclient_core::skinmc_capes: list URLs, "more pages" detection, the
 * Cloudflare-page check, and cape parsing over generated skinmc.net-like pages (card + render
 * pairs that must share the id, the 1200-unit gap edge with emoji, title links, the render-URL
 * and relative-link fallbacks), plus the search flow with a fake fetch.
 */
const { loadAt, ELECTRON } = require('../lib/loadAt.cjs');

const SUFFIX = '\nfetchText = async (url) => globalThis.__skinmcPage(url);\nmodule.exports.__test = { detectHasMore, listUrl, isChallengeHtml };\n';
const fresh = () => loadAt('skinmcCapes.cjs', ELECTRON, SUFFIX);

function filler(rng, max) {
  let s = '';
  for (let i = 0, n = rng.int(max); i < n; i++) s += rng.pick(['a', ' ', '\n', '<div>', '>', '"', 'é', '😀', 'x'.repeat(60)]);
  return s;
}

function card(rng) {
  const id = rng.pick(['1', '77', '77', '123456']);
  const other = rng.chance(0.15) ? rng.pick(['2', '770', '7']) : id;
  const scheme = rng.pick(['https', 'http', 'HTTPS']);
  const host = rng.chance(0.1) ? 'SkinMC.net' : 'skinmc.net';
  const attrs = rng.pick(['', ' class="card"', ` title="${rng.pick(['Red Cape', 'A &amp; B', '', 'It&#039;s'])}"`, ' title="a" title="b"']);
  const gap = rng.chance(0.15) ? '😀'.repeat(rng.pick([596, 597, 598])) : filler(rng, 5);
  const render = `src="https://skinmc.net/api/v1/renders/capes/${other}/${rng.pick(['front/256?x=1', 'face/320', ''])}"`;
  return `<a href="${scheme}://${host}/cape/${id}"${attrs}>${gap}<img ${render}></a>`;
}

function page(rng) {
  const parts = [];
  const r = rng.int(10);
  if (r < 6) for (let i = 0, n = rng.int(6); i < n; i++) parts.push(card(rng));
  else if (r < 8) {
    for (let i = 0, n = rng.int(4); i < n; i++) parts.push(`<img src="https://skinmc.net/api/v1/renders/capes/${rng.pick(['5', '6', '5'])}/face/${rng.pick(['320', '64', 'x'])}">`);
    if (rng.chance(0.5)) parts.push('<a href="https://skinmc.net/cape/5" title="Five">');
  } else {
    for (let i = 0, n = rng.int(4); i < n; i++) parts.push(`<a href="/cape/${rng.pick(['8', '9', '8'])}" title="${rng.pick(['Eight', '&lt;x&gt;', ''])}">`);
  }
  if (rng.chance(0.4)) parts.push(rng.pick(['<a href="/capes/custom?page=2">', '<a href="https://skinmc.net/capes/custom?q=x&page=3">', "<a href='/capes/custom?page=9'>", '<a href="/capes/custom?page=12">', '<a HREF="https://SKINMC.net/capes/custom?page=2">']));
  if (rng.chance(0.05)) parts.push('<title>Just a moment...</title>');
  return parts.join(filler(rng, 3));
}

module.exports = {
  name: 'skinmcCapes',
  module: 'skinmcCapes.cjs',
  errorClass: (err) => String(err?.message || err),
  node: {
    parse: (_, [html]) => fresh().parseSkinMcCapes(html),
    listUrl: (_, [opts]) => fresh().__test.listUrl(opts),
    detectHasMore: (_, [html, page]) => fresh().__test.detectHasMore(html, page),
    isChallenge: (_, [html]) => fresh().__test.isChallengeHtml(html),
    async search(_, [opts, html]) {
      globalThis.__skinmcPage = () => html;
      return fresh().searchSkinMcCapes(opts);
    },
  },
  cases(rng, count) {
    const out = [];
    for (let i = 0; i < Math.max(300, count); i++) {
      const k = rng.int(10);
      const opts = {};
      if (rng.chance(0.7)) opts.query = rng.pick(['', ' red cape ', 'a&b', 'ü', null]);
      if (rng.chance(0.7)) opts.page = rng.pick([1, 2, 0, '3', 2.5, 'x', null]);
      if (k < 4) out.push({ fn: 'parse', args: [page(rng)] });
      else if (k < 5) out.push({ fn: 'listUrl', args: [opts] });
      else if (k < 7) out.push({ fn: 'detectHasMore', args: [page(rng), opts.page ?? 1] });
      else if (k < 8) out.push({ fn: 'isChallenge', args: [rng.pick(['<title>Just a moment</title>', 'cf-mitigated', 'ENABLE JAVASCRIPT AND COOKIES TO CONTINUE', 'fine page', ''])] });
      else {
        if (rng.chance(0.5)) opts.limit = rng.pick([54, 2, 0, '1']);
        out.push({ fn: 'search', args: [opts, page(rng)] });
      }
    }
    return out;
  },
};
