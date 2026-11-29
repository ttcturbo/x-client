/**
 * skindex.cjs vs xclient_core::skindex: list/search URLs, "more pages" detection and skin
 * parsing over generated minecraftskins.com-like pages (case variants, gaps near the 400-unit
 * limit with emoji, alt text before and after the tag end, duplicates, entities, odd paths),
 * and the search flow with a fake fetch (the real site is never contacted).
 */
const { loadAt, ELECTRON } = require('../lib/loadAt.cjs');

const SUFFIX = '\nfetchText = async (url) => globalThis.__skindexPage(url);\nmodule.exports.__test = { detectHasMore };\n';
const fresh = () => loadAt('skindex.cjs', ELECTRON, SUFFIX);

const SLUGS = ['cool-skin', 'red--hoodie', 'Ünïcode-skin', 'emoji-😀-skin', 'x', '---', 'a%20b', 'q?x'];
const ALTS = ['Cool &amp; Skin', 'Tom&#039;s skin', '&lt;b&gt; bold', '  spaced  ', '', 'it&#x27;s', 'nbsp&nbsp;here', 'quote &quot;q&quot;'];

function filler(rng, max) {
  const n = rng.int(max);
  let s = '';
  for (let i = 0; i < n; i++) s += rng.pick(['a', ' ', '\n', '<div>', '</div>', '😀', 'é', '>', '"', 'x'.repeat(40)]);
  return s;
}

function skinBlock(rng) {
  const id = rng.pick(['1', '42', '42', '1234567', '0']);
  const slug = rng.pick(SLUGS);
  const href = rng.chance(0.1) ? 'HREF="/SKIN/' : 'href="/skin/';
  const src = rng.chance(0.1) ? 'SRC="/uploads/PREVIEW-SKINS/' : 'src="/uploads/preview-skins/';
  const path = rng.pick(['2024/01/01/cool.png', '2024/01/01/cool.png?v=3', 'a b/ü.png', '../../x.png', 'x\\y.png', '']);
  let alt = '';
  const a = rng.int(6);
  if (a === 0) alt = ` alt="${rng.pick(ALTS)}"`;
  else if (a === 1) alt = ` class="c" ALT="${rng.pick(ALTS)}" data-x="1"`;
  else if (a === 2) alt = ` alt="first" alt="second"`;
  else if (a === 3) alt = '> alt="after the tag end"';
  else if (a === 4) alt = ' alt="unclosed';
  const gap = rng.chance(0.15) ? '😀'.repeat(rng.pick([196, 197, 198])) : filler(rng, 6);
  return `<a ${href}${id}/${slug}/">${gap}<img ${src}${path}"${alt}>${filler(rng, 3)}</a>`;
}

function page(rng) {
  const parts = [];
  if (rng.chance(0.05)) parts.push(rng.pick(['<title>Just a moment...</title>', '<div class="cf-browser-verification">']));
  for (let i = 0, n = rng.int(10); i < n; i++) parts.push(skinBlock(rng), filler(rng, 4));
  if (rng.chance(0.5)) {
    for (const p of rng.pick([[2, 3], [5], [1], []])) {
      parts.push(rng.pick([`<a href="/${p}/">${p}</a>`, `<a href="/search/skin/${rng.pick(['cape', 'red+hoodie', 'a%2Fb'])}/${p}/">`, `<a HREF="/Search/Skin/x/y/${p}/">`, `<a href="/search/skin//${p}/">`]));
    }
  }
  if (rng.chance(0.1)) parts.push('<a href="/9999999999999999999999/">big</a>');
  return parts.join(filler(rng, 3));
}

const QUERIES = ['', '  ', 'red hoodie', '  red   hoodie ', 'a/b', 'ünï', 'cape', null, 5];
const PAGES = [1, 2, 0, -1, '3', 'abc', null, undefined, 2.5];

module.exports = {
  name: 'skindex',
  module: 'skindex.cjs',
  errorClass: (err) => String(err?.message || err),
  node: {
    parse: (_, [html, kind]) => fresh().parseSkindexHtml(html, kind),
    listUrl: (_, [opts]) => fresh().listUrl(opts),
    detectHasMore: (_, [html, page, kind, query]) => fresh().__test.detectHasMore(html, page, kind, query),
    async search(_, [opts, html]) {
      globalThis.__skindexPage = () => html;
      return fresh().searchSkindex(opts);
    },
  },
  cases(rng, count) {
    const out = [];
    for (let i = 0; i < Math.max(300, count); i++) {
      const k = rng.int(10);
      const kind = rng.pick(['skin', 'cape', 'other']);
      const opts = {};
      if (rng.chance(0.8)) opts.query = rng.pick(QUERIES);
      const pg = rng.pick(PAGES);
      if (pg !== undefined) opts.page = pg;
      if (rng.chance(0.7)) opts.kind = kind;
      if (k < 4) out.push({ fn: 'parse', args: [page(rng), kind] });
      else if (k < 6) out.push({ fn: 'listUrl', args: [opts] });
      else if (k < 8) out.push({ fn: 'detectHasMore', args: [page(rng), pg === undefined ? 1 : pg, kind, opts.query ?? ''] });
      else {
        if (rng.chance(0.5)) opts.limit = rng.pick([48, 2, 0, -1, '3', 2.5]);
        out.push({ fn: 'search', args: [opts, page(rng)] });
      }
    }
    return out;
  },
};
