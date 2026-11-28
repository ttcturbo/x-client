/**
 * Parse Fabric / Minecraft logs for incompatible-mod failures.
 * The Fabric Swing window is suppressed at launch (`-Dfabric.noGui=true`);
 * this payload drives X Client's own screen.
 */
function parseIncompatibleMods(...chunks) {
  const text = chunks.filter(Boolean).map(String).join('\n');
  if (!text) return null;
  const locked =
    /being used by another process|Error analyzing \[|Mod discovery failed/i.test(text);
  const hit =
    /incompatible mods found|incompatible fabric mods|ModResolutionException|are incompatible with the game|incompatible with each other/i.test(
      text,
    );
  if (!hit && !locked) return null;

  const issues = [];
  const seenIssues = new Set();
  const issueRe =
    /Mod ['']([^'']+)['']\s+\(([^)]+)\)\s+(\S+)\s+([^\n]+)/gi;
  let match;
  while ((match = issueRe.exec(text))) {
    const title = String(match[1] || '').trim();
    const slug = String(match[2] || '').trim();
    const version = String(match[3] || '').trim();
    const reason = String(match[4] || '')
      .replace(/\s+/g, ' ')
      .replace(/[.!]+$/, '')
      .trim();
    const key = (slug || title).toLowerCase();
    if (!title) continue;
    if (seenIssues.has(key)) {
      const prev = issues.find((item) => (item.slug || item.title).toLowerCase() === key);
      if (prev && reason && !prev.reason.includes(reason)) {
        const extra = reason.charAt(0).toUpperCase() + reason.slice(1);
        prev.reason = `${prev.reason}. ${extra}`;
      }
      continue;
    }
    seenIssues.add(key);
    issues.push({ title, slug, version, reason });
    if (issues.length >= 16) break;
  }

  const fixes = [];
  const seenFixes = new Set();
  // Fabric: "requires any 26.2.x version of 'Minecraft', but the version currently present is 26.3"
  const wrongMcRe =
    /requires\s+(?:any\s+)?([\d.]+(?:\.x)?)\s+version\s+of\s+['']?Minecraft['']?[^.\n]*?[.,]?\s*but\s+the\s+version\s+currently\s+present\s+is\s+([\d.]+)/gi;
  let wrongMc;
  while ((wrongMc = wrongMcRe.exec(text))) {
    const required = String(wrongMc[1] || '').trim();
    const present = String(wrongMc[2] || '').trim();
    const related = issues.find((item) =>
      /fabric-api|fabric api/i.test(`${item.title} ${item.slug} ${item.reason}`),
    ) || /fabric-api|fabric api/i.test(text);
    if (!related || seenFixes.has('fabric-api')) continue;
    seenFixes.add('fabric-api');
    fixes.push({
      kind: 'install',
      modId: 'fabric-api',
      version: present,
      label: `Fabric API for Minecraft ${present} (was ${required})`,
    });
  }

  // A mod present in a version too old for another mod ("PolyCompose is incompatible with any version before
  // 1.9.0 of mod 'OneConfig' (oneconfig), yet a conflicting version is present: 1.8.0"). Fabric's own
  // suggestion there is to downgrade the newer mod; updating the old one is the fix that sticks.
  const Q = `['‘’]`;
  const updateRes = [
    new RegExp(`incompatible with any version before\\s+(\\S+?)\\s+of mod\\s+${Q}([^'‘’]+)${Q}\\s+\\(([^)]+)\\)`, 'gi'),
    new RegExp(`requires version\\s+(\\S+?)\\s+or later of (?:mod\\s+)?${Q}?([^'‘’(,\\n]+?)${Q}?\\s+\\(([^)]+)\\),\\s*but only the wrong version is present`, 'gi'),
    new RegExp(`Replace mod\\s+${Q}([^'‘’]+)${Q}\\s+\\(([^)]+)\\)\\s+\\S+\\s+with version\\s+(\\S+?)\\s+or later`, 'gi'),
  ];
  const updated = new Set();
  updateRes.forEach((re, n) => {
    let m;
    while ((m = re.exec(text))) {
      const [version, title, modId] = n === 2 ? [m[3], m[1], m[2]] : [m[1], m[2], m[3]];
      const id = String(modId || '').trim();
      const key = id.toLowerCase();
      if (!id || seenFixes.has(key)) continue;
      seenFixes.add(key);
      updated.add(key);
      const v = String(version || '').replace(/[.,!]+$/, '');
      fixes.push({ kind: 'update', modId: id, version: v, label: `${String(title).trim()} ${v} or later` });
    }
  });

  // "Mod 'OneConfig' (oneconfig) 1.8.0 requires version 2.1.0 or later of compose-multiplatform, which is missing":
  // when the requiring mod is being updated anyway, its new version decides what it still needs.
  const neededByUpdated = new Set();
  const reqRe = new RegExp(`Mod\\s+${Q}[^'‘’]+${Q}\\s+\\(([^)]+)\\)\\s+\\S+\\s+requires[^\\n]*?of\\s+(?:mod\\s+)?${Q}?([^'‘’(,\\n]+?)${Q}?(?:\\s+\\(([^)]+)\\))?,\\s*which is missing`, 'gi');
  let req;
  while ((req = reqRe.exec(text))) {
    if (!updated.has(String(req[1]).trim().toLowerCase())) continue;
    neededByUpdated.add(String(req[3] || req[2]).trim().toLowerCase());
  }

  const installRe = /Install\s+([^,\n]+),\s*version\s+([^\n]+)/gi;
  let install;
  while ((install = installRe.exec(text))) {
    const modId = String(install[1] || '').trim();
    if (neededByUpdated.has(modId.toLowerCase())) continue;
    const version = String(install[2] || '')
      .trim()
      .replace(/\.+\s*$/, '')
      .replace(/\s+or later\s*$/i, '')
      .trim();
    const key = modId.toLowerCase();
    if (!modId || seenFixes.has(key)) continue;
    seenFixes.add(key);
    fixes.push({
      kind: 'install',
      modId,
      version,
      label: version ? `${modId} ${version} or later` : modId,
    });
    if (fixes.length >= 12) break;
  }

  const mods = issues.map(({ title, slug, version }) => ({ title, slug, version }));

  const lockRe = /Error analyzing \[[^\]]*[/\\]([^/\\]+\.jar)\]/gi;
  let lockMatch;
  while ((lockMatch = lockRe.exec(text))) {
    const fileName = String(lockMatch[1] || '').trim();
    const key = fileName.toLowerCase();
    if (!fileName || seenIssues.has(key)) continue;
    seenIssues.add(key);
    const title = fileName.replace(/\.jar$/i, '');
    mods.push({ title, slug: '', version: '' });
    issues.push({
      title,
      slug: '',
      version: '',
      reason: 'This jar was locked by another Minecraft process.',
    });
    if (mods.length >= 16) break;
  }

  const lines = text.split(/\r?\n/);
  const idx = lines.findIndex((line) =>
    /incompatible mods|ModResolutionException|incompatible with|Mod discovery failed|Error analyzing/i.test(
      line,
    ),
  );
  const detail = (idx >= 0 ? lines.slice(Math.max(0, idx - 1), idx + 24) : lines.slice(-24))
    .join('\n')
    .slice(0, 2200)
    // Don't leave half of an emoji (a lone surrogate) at the cut.
    .replace(/[\uD800-\uDBFF]$/, '');

  const missing = fixes.length > 0;
  const outdated = fixes.some((f) => f.kind === 'update');
  const subtitle = locked && !issues.some((item) => item.slug)
    ? 'A leftover Minecraft process had a mod file locked. Close the game, then Play again.'
    : outdated
      ? 'Minecraft closed before the world loaded. A mod is too old for the others; X Client can update it.'
      : missing
      ? 'Minecraft closed before the world loaded. A few mods are missing something they need.'
      : 'Minecraft closed before the world loaded. These mods cannot run together.';

  return {
    title: 'Incompatible mods',
    subtitle,
    mods,
    issues,
    fixes,
    detail,
  };
}

module.exports = { parseIncompatibleMods };
