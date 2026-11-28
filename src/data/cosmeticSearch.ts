export type CosmeticSearchHit = {
  id: string;
  /** Skin id on source site */
  skinId: string;
  title: string;
  description: string;
  /** Direct PNG texture URL */
  textureUrl: string;
  /** Preview render / thumbnail */
  iconUrl?: string;
  variant?: 'classic' | 'slim';
  kind: 'skin' | 'cape';
  source: 'skindex' | 'skinmc' | 'mineskin' | 'local' | 'account' | 'gallery';
  downloads?: number;
  addedAt?: number;
  pageUrl?: string;
  /** Absolute path for bundled gallery capes */
  filePath?: string;
};

export type CosmeticSearchResult = {
  items: CosmeticSearchHit[];
  total: number;
  page?: number;
  hasMore?: boolean;
};

/**
 * Browse skins from minecraftskins.com, or real cape textures from skinmc.net.
 */
export async function searchUploadedSkins(opts: {
  query?: string;
  limit?: number;
  page?: number;
  kind?: 'skin' | 'cape';
}): Promise<CosmeticSearchResult> {
  const limit = Math.min(54, Math.max(1, opts.limit ?? 48));
  const page = Math.max(1, opts.page ?? 1);
  const query = (opts.query || '').trim();
  const kind = opts.kind === 'cape' ? 'cape' : 'skin';

  if (typeof window !== 'undefined' && window.xclient?.browseSkindex) {
    const result = await window.xclient.browseSkindex({ query, page, limit, kind });
    if (!result.ok && result.message) {
      throw new Error(result.message);
    }
    return {
      items: (result.items || []).map((item) => ({
        ...(item as CosmeticSearchHit),
        filePath: (item as { filePath?: string }).filePath,
      })),
      total: Number(result.total) || (result.items || []).length,
      page: result.page || page,
      hasMore: Boolean(result.hasMore),
    };
  }

  throw new Error('Browse is only available in the desktop app');
}

/** @deprecated use searchUploadedSkins: kept name for callers */
export async function searchCosmetics(opts: {
  kind: 'skin' | 'cape';
  query?: string;
  source?: string;
  limit?: number;
  offset?: number;
  page?: number;
}): Promise<CosmeticSearchResult> {
  const page =
    opts.page ||
    Math.floor((opts.offset || 0) / (opts.limit || 48)) + 1;
  return searchUploadedSkins({
    query: opts.query,
    limit: opts.limit,
    page,
    kind: opts.kind,
  });
}
