import type { CatalogMod } from './curatedMods';

type ModrinthHit = {
  project_id: string;
  slug: string;
  title: string;
  description: string;
  categories: string[];
  downloads: number;
  icon_url: string | null;
  versions: string[];
  client_side: 'required' | 'optional' | 'unsupported';
  author?: string;
  display_categories?: string[];
  project_type?: string;
};

type SearchResponse = {
  hits: ModrinthHit[];
  total_hits: number;
};

export async function searchModrinth(opts: {
  query: string;
  version: string;
  loader: string;
  categorySlug?: string;
  /** Defaults to mod. Use resourcepack only from the Resource Packs category. */
  projectType?: 'mod' | 'resourcepack';
  limit?: number;
  offset?: number;
}): Promise<{ mods: CatalogMod[]; total: number }> {
  const projectType = opts.projectType ?? 'mod';
  const isResourcePack = projectType === 'resourcepack';

  const facets: string[][] = [
    [`project_type:${projectType}`],
    [`versions:${opts.version}`],
  ];

  // Mods: prefer client-sided. Resource packs: no client_side / loader facets.
  if (!isResourcePack) {
    facets.push(['client_side:required', 'client_side:optional']);
    if (opts.loader && opts.loader !== 'vanilla') {
      facets.push([`categories:${opts.loader}`]);
    }
  }

  if (opts.categorySlug) {
    facets.push([`categories:${opts.categorySlug}`]);
  }

  const params = new URLSearchParams({
    query: (opts.query || '').trim(),
    limit: String(opts.limit ?? 24),
    offset: String(opts.offset ?? 0),
    index: 'downloads',
    facets: JSON.stringify(facets),
  });

  const res = await fetch(`https://api.modrinth.com/v2/search?${params}`, {
    headers: { Accept: 'application/json' },
  });

  if (!res.ok) {
    throw new Error(`Modrinth search failed (${res.status})`);
  }

  const data = (await res.json()) as SearchResponse;

  const mods: CatalogMod[] = data.hits.map((hit) => ({
    id: isResourcePack ? `mrrp-${hit.project_id}` : `mr-${hit.project_id}`,
    slug: hit.slug,
    title: hit.title,
    description: hit.description,
    source: 'modrinth' as const,
    kind: isResourcePack ? ('resourcepack' as const) : ('mod' as const),
    categories: isResourcePack
      ? ['mr-resourcepacks', ...hit.categories.map((c) => `mr-${c}`)]
      : hit.categories.map((c) => `mr-${c}`),
    iconUrl: hit.icon_url ?? undefined,
    downloads: hit.downloads,
    versions: hit.versions?.slice(0, 8) ?? [opts.version],
    loaders: isResourcePack
      ? []
      : hit.categories.filter((c) =>
          ['fabric', 'forge', 'neoforge', 'quilt', 'liteloader'].includes(c),
        ),
    clientSide: hit.client_side ?? 'optional',
    author: hit.author,
  }));

  return { mods, total: data.total_hits };
}

export type ModrinthGalleryImage = {
  url: string;
  featured?: boolean;
  title?: string | null;
};

export type ModrinthProject = {
  id: string;
  slug: string;
  title: string;
  description: string;
  body?: string;
  icon_url: string | null;
  downloads: number;
  followers?: number;
  categories: string[];
  loaders?: string[];
  game_versions?: string[];
  published?: string;
  updated?: string;
  license?: { id?: string; name?: string };
  gallery?: ModrinthGalleryImage[];
  source_url?: string | null;
  issues_url?: string | null;
  wiki_url?: string | null;
  discord_url?: string | null;
};

export function modrinthProjectKey(mod: { id: string; slug: string; source: string }) {
  if (mod.id.startsWith('mrrp-')) return mod.id.slice(5);
  if (mod.id.startsWith('mr-')) return mod.id.slice(3);
  return mod.slug;
}

export async function fetchModrinthProject(idOrSlug: string): Promise<ModrinthProject | null> {
  const key = String(idOrSlug || '').trim();
  if (!key) return null;
  const res = await fetch(`https://api.modrinth.com/v2/project/${encodeURIComponent(key)}`, {
    headers: { Accept: 'application/json' },
  });
  if (!res.ok) return null;
  return (await res.json()) as ModrinthProject;
}
