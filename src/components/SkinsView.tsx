import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { searchCosmetics, type CosmeticSearchHit } from '../data/cosmeticSearch';
import type {
  CapeInfo,
  CosmeticLibraryItem,
  MsProfile,
  SkinProfileResult,
} from '../types/xclient';
import { CapePreviewImage, SkinViewer3D, type SkinPose } from './SkinViewer3D';
import { SkinThumb } from './SkinThumb';
import { pictureToCapeTexture } from '../lib/capeTexture';

const POSES: [SkinPose, string][] = [
  ['idle', 'Idle'],
  ['walk', 'Walk'],
  ['run', 'Run'],
  ['wave', 'Wave'],
  ['crouch', 'Crouch'],
];
const POSE_KEY = 'xclient.skins.pose';
const SPIN_KEY = 'xclient.skins.autoSpin';
const PANEL_KEY = 'xclient.skins.panel';
const TAB_KEY = 'xclient.skins.tab';

type Kind = 'skin' | 'cape';
type Variant = 'classic' | 'slim';
type ListTab = 'favorites' | 'recent' | 'saved' | 'browse';

const LIST_TABS: [ListTab, string][] = [
  ['favorites', 'Favorites'],
  ['recent', 'Recent'],
  ['saved', 'Saved'],
  ['browse', 'Browse'],
];

function readLocal(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function writeLocal(key: string, value: string | null) {
  try {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch {
    /* ignore */
  }
}

function loadPose(): SkinPose {
  const v = readLocal(POSE_KEY);
  return v && POSES.some(([id]) => id === v) ? (v as SkinPose) : 'walk';
}

function loadTab(kind: Kind): ListTab | null {
  const v = readLocal(`${TAB_KEY}.${kind}`);
  return v && LIST_TABS.some(([id]) => id === v) ? (v as ListTab) : null;
}

type Props = {
  account: MsProfile | null;
  onLogin: () => void;
  onStatus?: (message: string) => void;
};

type RecentCosmetic = {
  id: string;
  kind: Kind;
  title: string;
  previewUrl: string;
  filePath?: string;
  source?: string;
  mojangCapeId?: string;
  variant?: Variant;
  usedAt: number;
};

/** What the big preview is showing when it isn't your current skin. */
type SkinPreview = {
  url: string;
  title: string;
  source?: string;
  libraryId?: string;
  variant?: Variant;
};

/** Something that can be saved to the library: an existing entry, or a texture to download. */
type SaveTarget = {
  libraryId?: string;
  url?: string;
  title: string;
  source?: string;
  variant?: Variant;
};

const RECENT_LIMIT = 12;

function recentKey(uuid: string) {
  return `xclient-recent-cosmetics:${uuid || 'guest'}`;
}

function equippedKey(uuid: string, kind: Kind) {
  return `xclient-equipped-${kind}:${uuid || 'guest'}`;
}

function loadRecent(uuid: string): RecentCosmetic[] {
  try {
    const parsed = JSON.parse(readLocal(recentKey(uuid)) || '[]');
    return Array.isArray(parsed) ? parsed.filter((x) => x?.previewUrl && x?.kind) : [];
  } catch {
    return [];
  }
}

function saveRecentList(uuid: string, items: RecentCosmetic[]) {
  writeLocal(recentKey(uuid), JSON.stringify(items.slice(0, RECENT_LIMIT * 2)));
}

/** Which library entry you're wearing, tied to the texture URL Mojang gave back for it. */
type Equipped = { id: string; url?: string };

function loadEquipped(uuid: string, kind: Kind): Equipped | null {
  try {
    const v = JSON.parse(readLocal(equippedKey(uuid, kind)) || 'null');
    return v && typeof v.id === 'string' ? v : null;
  } catch {
    return null;
  }
}

function sourceLabel(source?: string): string {
  switch (source) {
    case 'builtin':
      return 'Included';
    case 'player':
      return 'Player skin';
    case 'account':
      return 'Minecraft account';
    case 'gallery':
      return 'X Client gallery';
    case 'skindex':
    case 'mineskin':
      return 'minecraftskins.com';
    case 'modrinth':
      return 'Modrinth';
    case 'url':
      return 'From a link';
    case 'local':
    case undefined:
    case '':
      return 'Uploaded';
    default:
      return source;
  }
}

function StarIcon({ filled }: { filled?: boolean }) {
  return (
    <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true">
      <path
        d="M12 3.2l2.6 5.6 6.1.7-4.5 4.2 1.2 6-5.4-3.1-5.4 3.1 1.2-6-4.5-4.2 6.1-.7z"
        fill={filled ? 'currentColor' : 'none'}
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function CloseIcon() {
  return (
    <svg viewBox="0 0 24 24" width="12" height="12" aria-hidden="true">
      <path d="M6 6l12 12M18 6L6 18" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" />
    </svg>
  );
}

type CardProps = {
  art: ReactNode;
  title: string;
  sub?: string;
  state?: 'wearing' | 'previewing' | null;
  favorite?: boolean;
  busy: boolean;
  onPreview?: () => void;
  onWear?: () => void;
  onFavorite?: () => void;
  onRemove?: () => void;
  removeLabel?: string;
  /** Ask once more before removing (deletes the file). */
  confirmRemove?: boolean;
};

function ItemCard({
  art,
  title,
  sub,
  state,
  favorite,
  busy,
  onPreview,
  onWear,
  onFavorite,
  onRemove,
  removeLabel = 'Remove',
  confirmRemove,
}: CardProps) {
  const [confirming, setConfirming] = useState(false);
  useEffect(() => {
    if (!confirming) return;
    const t = window.setTimeout(() => setConfirming(false), 2600);
    return () => window.clearTimeout(t);
  }, [confirming]);

  return (
    <div className={`sk-card${state ? ` is-${state}` : ''}${favorite ? ' is-favorite' : ''}`}>
      <button
        type="button"
        className="sk-card-art"
        onClick={onPreview}
        disabled={!onPreview}
        title={onPreview ? `Preview ${title}` : title}
        aria-label={`Preview ${title}`}
      >
        {art}
      </button>
      {onFavorite && (
        <button
          type="button"
          className={`sk-card-star${favorite ? ' on' : ''}`}
          aria-pressed={Boolean(favorite)}
          aria-label={favorite ? `Remove ${title} from favorites` : `Add ${title} to favorites`}
          title={favorite ? 'Remove from favorites' : 'Add to favorites'}
          disabled={busy}
          onClick={onFavorite}
        >
          <StarIcon filled={favorite} />
        </button>
      )}
      {onRemove && (
        <button
          type="button"
          className={`sk-card-remove${confirming ? ' confirming' : ''}`}
          aria-label={confirming ? `Click again to ${removeLabel.toLowerCase()} ${title}` : `${removeLabel} ${title}`}
          title={confirming ? 'Click again to confirm' : removeLabel}
          disabled={busy}
          onClick={() => {
            if (confirmRemove && !confirming) {
              setConfirming(true);
              return;
            }
            setConfirming(false);
            onRemove();
          }}
        >
          {confirming ? 'Delete?' : <CloseIcon />}
        </button>
      )}
      <div className="sk-card-foot">
        <strong title={title}>{title}</strong>
        {sub && <span className="sk-card-sub">{sub}</span>}
        {state === 'wearing' ? (
          <span className="sk-card-badge">Wearing</span>
        ) : onWear ? (
          <button type="button" className="sk-card-wear" disabled={busy} onClick={onWear}>
            Wear
          </button>
        ) : null}
      </div>
    </div>
  );
}

function EmptyNote({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className="sk-empty">
      <strong>{title}</strong>
      {children && <span>{children}</span>}
    </div>
  );
}

export function SkinsView({ account, onLogin, onStatus }: Props) {
  const [capeReview, setCapeReview] = useState<{ status: 'pending' | 'approved' | 'denied' | 'revoked' | null; reason: string | null }>({ status: null, reason: null });
  useEffect(() => {
    let alive = true;
    const load = async () => {
      try {
        const r = await window.xclient?.getCapeReviewStatus?.();
        if (alive && r) setCapeReview({ status: r.status, reason: r.reason });
      } catch {
        /* offline */
      }
    };
    void load();
    const t = window.setInterval(load, 60000);
    return () => {
      alive = false;
      window.clearInterval(t);
    };
  }, []);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [variant, setVariant] = useState<Variant>('classic');
  const [pose, setPose] = useState<SkinPose>(loadPose);
  const [autoSpin, setAutoSpin] = useState(() => readLocal(SPIN_KEY) === '1');
  const [panel, setPanel] = useState<Kind>(() => (readLocal(PANEL_KEY) === 'cape' ? 'cape' : 'skin'));
  const [skinTab, setSkinTab] = useState<ListTab>(() => loadTab('skin') || 'saved');
  const [capeTab, setCapeTab] = useState<ListTab>(() => loadTab('cape') || 'saved');
  const [savedFilter, setSavedFilter] = useState('');

  const [findInput, setFindInput] = useState('');
  const [findBusy, setFindBusy] = useState(false);
  const [data, setData] = useState<SkinProfileResult | null>(null);
  const [previewCapeUrl, setPreviewCapeUrl] = useState<string | null>(null);
  const [skinPreview, setSkinPreview] = useState<SkinPreview | null>(null);
  const [showElytra, setShowElytra] = useState(false);
  const [librarySkins, setLibrarySkins] = useState<CosmeticLibraryItem[]>([]);
  const [libraryCapes, setLibraryCapes] = useState<CosmeticLibraryItem[]>([]);
  const [recent, setRecent] = useState<RecentCosmetic[]>([]);
  const [equippedSkin, setEquippedSkin] = useState<Equipped | null>(null);
  const [equippedCape, setEquippedCape] = useState<Equipped | null>(null);

  const [skinBrowseQuery, setSkinBrowseQuery] = useState('');
  const [skinBrowseItems, setSkinBrowseItems] = useState<CosmeticSearchHit[]>([]);
  const [skinBrowsePage, setSkinBrowsePage] = useState(1);
  const [skinBrowseHasMore, setSkinBrowseHasMore] = useState(false);
  const [skinBrowseLoading, setSkinBrowseLoading] = useState(false);
  const [skinBrowseLoadingMore, setSkinBrowseLoadingMore] = useState(false);
  const [skinBrowseError, setSkinBrowseError] = useState<string | null>(null);

  const [capeBrowseQuery, setCapeBrowseQuery] = useState('');
  const [capeBrowseItems, setCapeBrowseItems] = useState<CosmeticSearchHit[]>([]);
  const [capeBrowsePage, setCapeBrowsePage] = useState(1);
  const [capeBrowseHasMore, setCapeBrowseHasMore] = useState(false);
  const [capeBrowseLoading, setCapeBrowseLoading] = useState(false);
  const [capeBrowseLoadingMore, setCapeBrowseLoadingMore] = useState(false);
  const [capeBrowseError, setCapeBrowseError] = useState<string | null>(null);
  const accountKey = account?.uuid?.replace(/-/g, '') || '';

  const choosePose = (next: SkinPose) => {
    setPose(next);
    writeLocal(POSE_KEY, next);
  };

  const toggleAutoSpin = () => {
    setAutoSpin((on) => {
      writeLocal(SPIN_KEY, on ? '0' : '1');
      return !on;
    });
  };

  const choosePanel = (next: Kind) => {
    setPanel(next);
    writeLocal(PANEL_KEY, next);
  };

  const chooseTab = (kind: Kind, next: ListTab) => {
    if (kind === 'skin') setSkinTab(next);
    else setCapeTab(next);
    writeLocal(`${TAB_KEY}.${kind}`, next);
  };

  const rememberEquipped = useCallback(
    (kind: Kind, value: Equipped | null) => {
      if (kind === 'skin') setEquippedSkin(value);
      else setEquippedCape(value);
      writeLocal(equippedKey(accountKey, kind), value ? JSON.stringify(value) : null);
      if (kind === 'cape') window.dispatchEvent(new Event('xclient:cape-changed'));
    },
    [accountKey],
  );

  const pushRecent = useCallback(
    (entry: Omit<RecentCosmetic, 'usedAt'>) => {
      if (!entry.previewUrl) return;
      setRecent((prev) => {
        const next = [
          { ...entry, usedAt: Date.now() },
          ...prev.filter((x) => !(x.kind === entry.kind && x.id === entry.id)),
        ].slice(0, RECENT_LIMIT * 2);
        saveRecentList(accountKey, next);
        return next;
      });
    },
    [accountKey],
  );

  const dropRecent = (item: RecentCosmetic) => {
    setRecent((prev) => {
      const next = prev.filter((x) => !(x.kind === item.kind && x.id === item.id));
      saveRecentList(accountKey, next);
      return next;
    });
  };

  const recentSkins = useMemo(
    () => recent.filter((r) => r.kind === 'skin').slice(0, RECENT_LIMIT),
    [recent],
  );
  const recentCapes = useMemo(
    () => recent.filter((r) => r.kind === 'cape').slice(0, RECENT_LIMIT),
    [recent],
  );

  const setLibrary = useCallback(
    (r?: { skins?: CosmeticLibraryItem[]; capes?: CosmeticLibraryItem[] } | null) => {
      if (r?.skins) setLibrarySkins(r.skins);
      if (r?.capes) setLibraryCapes(r.capes);
    },
    [],
  );

  const applyResult = useCallback(
    (result: SkinProfileResult, okMessage?: string) => {
      if (result.ok) {
        setData(result);
        setPreviewCapeUrl(result.activeCape?.url || null);
        setSkinPreview(null);
        setShowElytra(false);
        if (result.activeSkin?.variant) {
          setVariant(result.activeSkin.variant.toLowerCase() === 'slim' ? 'slim' : 'classic');
        }
        onStatus?.(okMessage || result.message);
      } else {
        onStatus?.(result.message);
        if (result.needsLogin) setData(result);
      }
      return result.ok;
    },
    [onStatus],
  );

  const refreshLibrary = useCallback(async () => {
    if (!window.xclient?.listCosmetics) return;
    try {
      setLibrary(await window.xclient.listCosmetics());
    } catch (err) {
      console.warn('[X Client] Loading your skins and capes failed:', err);
    }
  }, [setLibrary]);

  const refresh = useCallback(async () => {
    if (!window.xclient?.getSkinProfile) {
      setLoading(false);
      setData({
        ok: false,
        needsLogin: true,
        message: 'Skin editing is only available in the desktop app.',
        skins: [],
        capes: [],
      });
      return;
    }
    setLoading(true);
    try {
      const result = await window.xclient.getSkinProfile();
      if (result.ok) {
        setData(result);
        setPreviewCapeUrl((cur) => cur || result.activeCape?.url || null);
        if (result.activeSkin?.variant) {
          setVariant(result.activeSkin.variant.toLowerCase() === 'slim' ? 'slim' : 'classic');
        }
      } else {
        onStatus?.(result.message);
        if (result.needsLogin) setData(result);
        else if (Array.isArray(result.capes) && result.capes.length) {
          const incoming = result.capes;
          setData((prev) => {
            if (!prev?.ok) return prev;
            const seen = new Set((prev.capes || []).map((c) => c.id || c.url));
            const extra = incoming.filter((c) => !seen.has(c.id) && !seen.has(c.url));
            return extra.length ? { ...prev, capes: [...(prev.capes || []), ...extra] } : prev;
          });
        }
      }
      await refreshLibrary();
    } catch (err) {
      const message = err instanceof Error ? err.message : 'Could not load skins';
      setData({ ok: false, message, skins: [], capes: [] });
      onStatus?.(message);
    } finally {
      setLoading(false);
    }
  }, [onStatus, refreshLibrary]);

  useEffect(() => {
    setRecent(loadRecent(accountKey));
    setEquippedSkin(loadEquipped(accountKey, 'skin'));
    setEquippedCape(loadEquipped(accountKey, 'cape'));
  }, [accountKey]);

  useEffect(() => {
    void refresh();
  }, [account?.uuid, refresh]);

  const skinPreviewRef = useRef(skinPreview);
  const previewCapeRef = useRef(previewCapeUrl);
  const activeCapeRef = useRef(data?.activeCape?.url || null);
  skinPreviewRef.current = skinPreview;
  previewCapeRef.current = previewCapeUrl;
  activeCapeRef.current = data?.activeCape?.url || null;

  useEffect(() => {
    if (!window.xclient?.onSkinProfileUpdated) return;
    return window.xclient.onSkinProfileUpdated((payload) => {
      if (!payload?.ok) return;
      setData(payload);
      if (payload.activeSkin?.variant) {
        setVariant(payload.activeSkin.variant.toLowerCase() === 'slim' ? 'slim' : 'classic');
      }
      const customCapePreview =
        previewCapeRef.current &&
        previewCapeRef.current !== activeCapeRef.current &&
        previewCapeRef.current !== payload.activeCape?.url;
      if (!customCapePreview) {
        setPreviewCapeUrl(payload.activeCape?.url || null);
      }
      if (payload.notices?.length) {
        onStatus?.(payload.notices.join(' · '));
      }
    });
  }, [onStatus]);

  const runBrowse = useCallback(
    async (kind: Kind, { page = 1, append = false }: { page?: number; append?: boolean } = {}) => {
      const query = kind === 'skin' ? skinBrowseQuery : capeBrowseQuery;
      if (append) {
        if (kind === 'skin') setSkinBrowseLoadingMore(true);
        else setCapeBrowseLoadingMore(true);
      } else if (kind === 'skin') {
        setSkinBrowseLoading(true);
        setSkinBrowseError(null);
      } else {
        setCapeBrowseLoading(true);
        setCapeBrowseError(null);
      }
      try {
        const result = await searchCosmetics({ kind, query, limit: 36, page });
        const merge = (prev: CosmeticSearchHit[]) => {
          if (!append) return result.items;
          const seen = new Set(prev.map((i) => i.id));
          return [...prev, ...result.items.filter((i) => !seen.has(i.id))];
        };
        if (kind === 'skin') {
          setSkinBrowsePage(page);
          setSkinBrowseHasMore(Boolean(result.hasMore));
          setSkinBrowseItems(merge);
        } else {
          setCapeBrowsePage(page);
          setCapeBrowseHasMore(Boolean(result.hasMore));
          setCapeBrowseItems(merge);
        }
      } catch (err) {
        const message = err instanceof Error ? err.message : 'Browse failed';
        if (kind === 'skin') {
          if (!append) setSkinBrowseItems([]);
          setSkinBrowseHasMore(false);
          setSkinBrowseError(message);
        } else {
          if (!append) setCapeBrowseItems([]);
          setCapeBrowseHasMore(false);
          setCapeBrowseError(message);
        }
      } finally {
        setSkinBrowseLoading(false);
        setSkinBrowseLoadingMore(false);
        setCapeBrowseLoading(false);
        setCapeBrowseLoadingMore(false);
      }
    },
    [capeBrowseQuery, skinBrowseQuery],
  );

  useEffect(() => {
    if (skinTab === 'browse' && skinBrowseItems.length === 0) void runBrowse('skin');
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [skinTab]);

  useEffect(() => {
    if (capeTab === 'browse' && capeBrowseItems.length === 0) void runBrowse('cape');
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [capeTab]);

  const run = async (fn: () => Promise<SkinProfileResult>, okMessage?: string) => {
    setBusy(true);
    try {
      return applyResult(await fn(), okMessage);
    } catch (err) {
      onStatus?.(err instanceof Error ? err.message : 'Skin action failed');
      return false;
    } finally {
      setBusy(false);
    }
  };

  const uuid = data?.uuid || accountKey;
  const activeSkinUrl = data?.activeSkin?.url || null;
  const skinUrl = skinPreview?.url || activeSkinUrl || (uuid ? `https://mc-heads.net/skin/${uuid}` : null);
  const capes: CapeInfo[] = data?.capes || [];
  const capeUrl = previewCapeUrl;
  const viewingElytra = Boolean(capeUrl && showElytra);

  /** The saved skin you're wearing, when we know it (worn through X Client since). */
  const wearingSkinId =
    equippedSkin && (!equippedSkin.url || !activeSkinUrl || equippedSkin.url === activeSkinUrl)
      ? equippedSkin.id
      : null;
  const wearingSkin = librarySkins.find((s) => s.id === wearingSkinId) || null;

  /** The cape you actually have on: an X Client cape you wore here, else your Minecraft cape. */
  const wornCapeUrl =
    libraryCapes.find((c) => c.id === equippedCape?.id)?.dataUrl || data?.activeCape?.url || null;

  // Once the library loads, start the preview on the X Client cape you're wearing.
  useEffect(() => {
    if (!wornCapeUrl) return;
    setPreviewCapeUrl((cur) => (!cur || cur === data?.activeCape?.url ? wornCapeUrl : cur));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [wornCapeUrl]);

  const favoriteSkins = useMemo(() => librarySkins.filter((s) => s.favorite), [librarySkins]);
  const favoriteCapes = useMemo(() => libraryCapes.filter((c) => c.favorite), [libraryCapes]);

  // Remember the skin you had before changing anything, so it's one click away in Recent.
  useEffect(() => {
    if (!activeSkinUrl || !data?.activeSkin) return;
    if (wearingSkinId) return;
    if (recent.some((r) => r.kind === 'skin' && r.previewUrl === activeSkinUrl)) return;
    pushRecent({
      id: `account-${data.activeSkin.id || activeSkinUrl.slice(-24)}`,
      kind: 'skin',
      title: 'Account skin',
      previewUrl: activeSkinUrl,
      source: 'account',
      variant: data.activeSkin.variant?.toLowerCase() === 'slim' ? 'slim' : 'classic',
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeSkinUrl]);

  const selectCape = (url: string | null, { resetElytra = true } = {}) => {
    setPreviewCapeUrl(url);
    if (resetElytra) setShowElytra(false);
  };

  const previewSkin = (next: SkinPreview) => {
    setSkinPreview(next);
    if (next.variant) setVariant(next.variant);
  };

  const previewLibrarySkin = (item: CosmeticLibraryItem) =>
    previewSkin({
      url: item.dataUrl,
      title: item.title,
      source: item.source,
      libraryId: item.id,
      variant: item.variant,
    });

  /** Saved entry for a target, saving it to the library first when it isn't there yet. */
  const ensureSaved = async (kind: Kind, target: SaveTarget): Promise<CosmeticLibraryItem | null> => {
    const lib = (kind === 'skin' ? librarySkins : libraryCapes).find((i) => i.id === target.libraryId);
    if (lib) return lib;
    if (!target.url || !window.xclient?.importCosmeticFromUrl) {
      onStatus?.('That one can’t be saved.');
      return null;
    }
    const saved = await window.xclient.importCosmeticFromUrl({
      kind,
      url: target.url,
      title: target.title,
      source: target.source || 'url',
      variant: target.variant,
    });
    setLibrary(saved);
    if (!saved.ok || !saved.entry) {
      onStatus?.(saved.message || 'Could not save that');
      return null;
    }
    const entry = saved.entry;
    // A Recent card that wasn't saved before now points at its saved copy (keeps its star in sync).
    if (target.libraryId && target.libraryId !== entry.id) {
      setRecent((prev) => {
        const next = prev
          .map((r) =>
            r.kind === kind && r.id === target.libraryId
              ? { ...r, id: entry.id, filePath: entry.filePath, previewUrl: entry.dataUrl }
              : r,
          )
          .filter((r, i, all) => all.findIndex((o) => o.kind === r.kind && o.id === r.id) === i);
        saveRecentList(accountKey, next);
        return next;
      });
    }
    return entry;
  };

  const setFavorite = async (kind: Kind, item: CosmeticLibraryItem, favorite: boolean) => {
    if (!window.xclient?.updateCosmetic) return;
    const r = await window.xclient.updateCosmetic({ id: item.id, kind, favorite });
    setLibrary(r);
    onStatus?.(r.message);
  };

  /** Star toggle: saves the item first if needed, then stars or unstars it. */
  const toggleFavorite = async (kind: Kind, target: SaveTarget) => {
    setBusy(true);
    try {
      const existing = (kind === 'skin' ? librarySkins : libraryCapes).find((i) => i.id === target.libraryId);
      const lib = existing || (await ensureSaved(kind, target));
      if (lib) await setFavorite(kind, lib, existing ? !existing.favorite : true);
    } catch (err) {
      onStatus?.(err instanceof Error ? err.message : 'Could not update favorites');
    } finally {
      setBusy(false);
    }
  };

  const libraryFavorite = (kind: Kind, id?: string) =>
    Boolean(id && (kind === 'skin' ? librarySkins : libraryCapes).find((i) => i.id === id)?.favorite);

  /** Wear a skin: it's saved to the library (once), uploaded to Mojang and added to Recent. */
  const wearSkin = async (target: SaveTarget) => {
    if (!window.xclient?.uploadSkin) {
      onStatus?.('Changing skins is only available in the desktop app');
      return;
    }
    const model = target.variant || variant;
    setBusy(true);
    try {
      const lib = await ensureSaved('skin', { ...target, variant: model });
      if (!lib) return;
      setVariant(model);
      const result = await window.xclient.uploadSkin({ filePath: lib.filePath, variant: model });
      if (!applyResult(result, `Now wearing ${lib.title}`)) return;
      rememberEquipped('skin', { id: lib.id, url: result.activeSkin?.url });
      pushRecent({
        id: lib.id,
        kind: 'skin',
        title: lib.title,
        previewUrl: lib.dataUrl,
        filePath: lib.filePath,
        source: lib.source,
        variant: model,
      });
      if (lib.variant !== model && window.xclient.updateCosmetic) {
        setLibrary(await window.xclient.updateCosmetic({ id: lib.id, kind: 'skin', variant: model }));
      }
    } catch (err) {
      onStatus?.(err instanceof Error ? err.message : 'Could not change your skin');
    } finally {
      setBusy(false);
    }
  };

  const wearLibrarySkin = (item: CosmeticLibraryItem) =>
    wearSkin({
      libraryId: item.id,
      url: item.dataUrl,
      title: item.title,
      source: item.source,
      variant: item.variant,
    });

  const refreshCapeReview = async () => {
    try {
      const r = await window.xclient?.getCapeReviewStatus?.();
      if (r) setCapeReview({ status: r.status, reason: r.reason });
    } catch {
      /* offline: keep the last known status */
    }
  };

  const wearSharedCapeFile = async (item: { filePath: string; id: string; title: string; dataUrl: string; source?: string }) => {
    if (!window.xclient?.wearSharedCape) return;
    const worn = await window.xclient.wearSharedCape({
      filePath: item.filePath,
      capeId: item.id,
      title: item.title,
    });
    onStatus?.(worn.message || `Wearing cape · ${item.title}`);
    void refreshCapeReview();
    rememberEquipped('cape', { id: item.id });
    pushRecent({
      id: item.id,
      kind: 'cape',
      title: item.title,
      previewUrl: item.dataUrl,
      filePath: item.filePath,
      source: item.source,
    });
  };

  /**
   * A plain picture (not a cape-layout texture) is rebuilt into a real cape texture, with the
   * picture fitted on the back panel and the elytra, and saved in place of the original.
   */
  const asCapeTexture = async (item: CosmeticLibraryItem): Promise<CosmeticLibraryItem> => {
    let texture: string | null = null;
    try {
      texture = await pictureToCapeTexture(item.dataUrl);
    } catch {
      return item;
    }
    if (!texture || !window.xclient?.importCosmeticFromUrl) return item;
    const saved = await window.xclient.importCosmeticFromUrl({
      kind: 'cape',
      url: texture,
      title: item.title,
      source: item.source === 'builtin' ? 'local' : item.source || 'local',
    });
    if (!saved.ok || !saved.entry) {
      setLibrary(saved);
      return item;
    }
    const removed = await window.xclient?.removeCosmetic?.({ id: item.id, kind: 'cape' });
    setLibrary(removed?.ok ? removed : saved);
    onStatus?.(`Fitted “${item.title}” onto a cape`);
    return { ...saved.entry, favorite: item.favorite };
  };

  const wearLibraryCape = async (original: CosmeticLibraryItem) => {
    setBusy(true);
    let item = original;
    try {
      item = await asCapeTexture(original);
    } finally {
      setBusy(false);
    }
    selectCape(item.dataUrl);
    setBusy(true);
    try {
      await wearSharedCapeFile(item);
    } catch (err) {
      onStatus?.(err instanceof Error ? err.message : 'Could not wear cape');
    } finally {
      setBusy(false);
    }
  };

  const wearAccountCape = async (cape: CapeInfo) => {
    selectCape(cape.url);
    pushRecent({
      id: cape.id,
      kind: 'cape',
      title: cape.alias,
      previewUrl: cape.url,
      source: 'account',
      mojangCapeId: cape.id,
    });
    // An X Client cape is drawn over your Minecraft cape in-game, so take it off first.
    if (equippedCape) {
      setBusy(true);
      try {
        if (window.xclient?.clearSharedCape) await window.xclient.clearSharedCape();
        rememberEquipped('cape', null);
      } catch (err) {
        onStatus?.(err instanceof Error ? err.message : 'Could not take off your X Client cape');
        return;
      } finally {
        setBusy(false);
      }
    }
    if (cape.state !== 'ACTIVE') {
      await run(() => window.xclient!.activateCape(cape.id), `Equipped ${cape.alias}`);
    } else {
      onStatus?.(`Wearing ${cape.alias}`);
    }
  };

  const hideCape = async () => {
    selectCape(null);
    setBusy(true);
    try {
      if (window.xclient?.clearSharedCape) await window.xclient.clearSharedCape();
      rememberEquipped('cape', null);
      await run(() => window.xclient!.hideCape(), 'Cape hidden');
    } finally {
      setBusy(false);
    }
  };

  const wearRecent = async (item: RecentCosmetic) => {
    if (item.kind === 'skin') {
      await wearSkin({
        libraryId: item.id,
        url: item.previewUrl,
        title: item.title,
        source: item.source,
        variant: item.variant,
      });
      return;
    }
    const owned = item.mojangCapeId ? capes.find((c) => c.id === item.mojangCapeId) : null;
    if (owned) {
      await wearAccountCape(owned);
      return;
    }
    selectCape(item.previewUrl);
    setBusy(true);
    try {
      const lib = await ensureSaved('cape', { libraryId: item.id, url: item.previewUrl, title: item.title, source: item.source });
      if (lib) await wearSharedCapeFile(lib);
    } catch (err) {
      onStatus?.(err instanceof Error ? err.message : 'Could not wear cape');
    } finally {
      setBusy(false);
    }
  };

  const removeLibraryItem = async (kind: Kind, item: CosmeticLibraryItem) => {
    const r = await window.xclient?.removeCosmetic?.({ id: item.id, kind });
    setLibrary(r);
    if (kind === 'cape' && previewCapeUrl === item.dataUrl) selectCape(data?.activeCape?.url || null);
    if (kind === 'skin' && skinPreview?.libraryId === item.id) setSkinPreview(null);
    onStatus?.(r?.message || 'Removed');
  };

  /** Player name → their skin, or a link → that texture. Shown in the preview to wear or save. */
  const findSkin = async () => {
    const q = findInput.trim();
    if (!q) return;
    if (/^(https?:|data:image\/png)/i.test(q)) {
      previewSkin({ url: q, title: 'Skin from link', source: 'url' });
      onStatus?.('Previewing the skin from that link');
      return;
    }
    if (!window.xclient?.fetchPlayerSkin) {
      onStatus?.('Finding player skins is only available in the desktop app');
      return;
    }
    setFindBusy(true);
    try {
      const result = await window.xclient.fetchPlayerSkin({ name: q, variant, apply: false });
      const url = result.previewUrl || result.skinUrl;
      if (!result.ok || !url) {
        onStatus?.(result.message || 'Could not find that player');
        return;
      }
      previewSkin({ url, title: `${result.playerName || q}'s skin`, source: 'player' });
      setFindInput(result.playerName || q);
      onStatus?.(`Previewing ${result.playerName || q}'s skin`);
    } catch (err) {
      onStatus?.(err instanceof Error ? err.message : 'Could not find that player');
    } finally {
      setFindBusy(false);
    }
  };

  const uploadFile = async (kind: Kind) => {
    const files = await window.xclient?.pickFiles?.({
      title: kind === 'cape' ? 'Choose a cape PNG' : 'Choose a Minecraft skin PNG',
      filters: [{ name: 'PNG', extensions: ['png'] }],
    });
    const file = files?.[0];
    if (!file?.path || !window.xclient?.importCosmeticFile) return;
    setBusy(true);
    let entry: CosmeticLibraryItem | undefined;
    try {
      const result = await window.xclient.importCosmeticFile({
        kind,
        filePath: file.path,
        title: file.name.replace(/\.png$/i, ''),
      });
      setLibrary(result);
      if (!result.ok || !result.entry) {
        onStatus?.(result.message);
        return;
      }
      entry = result.entry;
    } catch (err) {
      onStatus?.(err instanceof Error ? err.message : 'Import failed');
      return;
    } finally {
      setBusy(false);
    }
    chooseTab(kind, 'saved');
    if (kind === 'cape') await wearLibraryCape(entry);
    else await wearLibrarySkin({ ...entry, variant });
  };

  const browseHitTarget = (hit: CosmeticSearchHit): SaveTarget => ({
    url: hit.textureUrl || hit.iconUrl,
    title: hit.title,
    source: hit.source,
    variant: hit.variant,
  });

  const wearBrowseHit = async (hit: CosmeticSearchHit) => {
    if (hit.kind !== 'cape') {
      await wearSkin(browseHitTarget(hit));
      return;
    }
    if (hit.source === 'account') {
      const owned = capes.find((c) => c.id === hit.skinId);
      if (owned) await wearAccountCape(owned);
      else selectCape(hit.textureUrl || hit.iconUrl || null);
      return;
    }
    selectCape(hit.textureUrl || hit.iconUrl || null);
    setBusy(true);
    try {
      let lib: CosmeticLibraryItem | null | undefined;
      if (hit.source === 'gallery' && hit.filePath && window.xclient?.importCosmeticFile) {
        const saved = await window.xclient.importCosmeticFile({
          kind: 'cape',
          filePath: hit.filePath,
          title: hit.title,
          source: 'gallery',
        });
        setLibrary(saved);
        lib = saved.entry;
      } else if (hit.source === 'local') {
        lib = libraryCapes.find((c) => c.id === hit.skinId || c.dataUrl === hit.textureUrl);
      } else {
        lib = await ensureSaved('cape', browseHitTarget(hit));
      }
      if (lib) await wearSharedCapeFile(lib);
      else onStatus?.(`Previewing cape · ${hit.title}`);
    } catch (err) {
      onStatus?.(err instanceof Error ? err.message : 'Cape import failed');
    } finally {
      setBusy(false);
    }
  };

  if (!account) {
    return (
      <div className="skins-page">
        <div className="skins-empty">
          <h2>Skins &amp; capes</h2>
          <p>Sign in with Microsoft to change your Minecraft skin and equip owned capes.</p>
          <button type="button" className="btn btn-primary" onClick={onLogin}>
            Sign in
          </button>
        </div>
      </div>
    );
  }

  // -- What the preview is showing --
  const previewingSkin = Boolean(skinPreview && skinPreview.libraryId !== wearingSkinId);
  const shownSkinTarget: SaveTarget | null = skinPreview
    ? skinPreview
    : wearingSkin
      ? { libraryId: wearingSkin.id, url: wearingSkin.dataUrl, title: wearingSkin.title, source: wearingSkin.source }
      : activeSkinUrl
        ? { url: activeSkinUrl, title: 'Account skin', source: 'account' }
        : null;
  const shownSkinFavorite = libraryFavorite('skin', shownSkinTarget?.libraryId);
  const capeName = capeUrl
    ? libraryCapes.find((c) => c.dataUrl === capeUrl)?.title ||
      capes.find((c) => c.url === capeUrl)?.alias ||
      data?.activeCape?.alias ||
      'Cape'
    : null;
  const previewingCape = Boolean(capeUrl && capeUrl !== wornCapeUrl);

  const skinArt = (src: string) => <SkinThumb src={src} className="skin-thumb skin-thumb-card" />;
  const capeArt = (src: string, title: string) => (
    <CapePreviewImage url={src} asElytra={false} alt={title} />
  );

  // -- Card lists --
  const librarySkinCard = (item: CosmeticLibraryItem) => (
    <ItemCard
      key={item.id}
      art={skinArt(item.dataUrl)}
      title={item.title}
      sub={`${sourceLabel(item.source)}${item.variant === 'slim' ? ' · Slim' : ''}`}
      state={item.id === wearingSkinId ? 'wearing' : skinPreview?.libraryId === item.id ? 'previewing' : null}
      favorite={item.favorite}
      busy={busy}
      onPreview={() => previewLibrarySkin(item)}
      onWear={() => void wearLibrarySkin(item)}
      onFavorite={() => void setFavorite('skin', item, !item.favorite)}
      onRemove={() => void removeLibraryItem('skin', item)}
      removeLabel="Delete"
      confirmRemove
    />
  );

  const libraryCapeCard = (item: CosmeticLibraryItem) => (
    <ItemCard
      key={item.id}
      art={capeArt(item.dataUrl, item.title)}
      title={item.title}
      sub={sourceLabel(item.source)}
      state={item.id === equippedCape?.id ? 'wearing' : capeUrl === item.dataUrl ? 'previewing' : null}
      favorite={item.favorite}
      busy={busy}
      onPreview={() => void asCapeTexture(item).then((fixed) => selectCape(fixed.dataUrl))}
      onWear={() => void wearLibraryCape(item)}
      onFavorite={() => void setFavorite('cape', item, !item.favorite)}
      onRemove={item.source === 'builtin' ? undefined : () => void removeLibraryItem('cape', item)}
      removeLabel="Delete"
      confirmRemove
    />
  );

  const recentCard = (item: RecentCosmetic) => {
    const isCape = item.kind === 'cape';
    const owned = isCape && item.mojangCapeId ? capes.find((c) => c.id === item.mojangCapeId) : null;
    const wearing = isCape
      ? owned
        ? owned.state === 'ACTIVE' && !equippedCape
        : item.id === equippedCape?.id
      : item.id === wearingSkinId || (!wearingSkinId && item.previewUrl === activeSkinUrl);
    const previewing = isCape ? capeUrl === item.previewUrl : skinPreview?.url === item.previewUrl;
    return (
      <ItemCard
        key={`${item.kind}-${item.id}`}
        art={isCape ? capeArt(item.previewUrl, item.title) : skinArt(item.previewUrl)}
        title={item.title}
        sub={sourceLabel(item.source)}
        state={wearing ? 'wearing' : previewing ? 'previewing' : null}
        favorite={libraryFavorite(item.kind, item.id)}
        busy={busy}
        onPreview={() =>
          isCape
            ? selectCape(item.previewUrl)
            : previewSkin({
                url: item.previewUrl,
                title: item.title,
                source: item.source,
                libraryId: librarySkins.some((s) => s.id === item.id) ? item.id : undefined,
                variant: item.variant,
              })
        }
        onWear={() => void wearRecent(item)}
        onFavorite={
          owned
            ? undefined
            : () =>
                void toggleFavorite(item.kind, {
                  libraryId: item.id,
                  url: item.previewUrl,
                  title: item.title,
                  source: item.source,
                  variant: item.variant,
                })
        }
        onRemove={() => dropRecent(item)}
        removeLabel="Remove from recent"
      />
    );
  };

  const browseCard = (hit: CosmeticSearchHit) => {
    // X Client gallery capes show their back panel (and play when animated), like saved capes.
    const art = hit.kind === 'cape' && hit.source === 'gallery' && hit.textureUrl ? (
      capeArt(hit.textureUrl, hit.title)
    ) : hit.iconUrl ? (
      <img src={hit.iconUrl} alt="" className="sk-browse-img" loading="lazy" />
    ) : (
      <span className="sk-browse-missing">?</span>
    );
    const url = hit.textureUrl || hit.iconUrl;
    const canSave = hit.source !== 'account' && hit.source !== 'local' && Boolean(url?.startsWith('https:'));
    return (
      <ItemCard
        key={hit.id}
        art={art}
        title={hit.title}
        sub={hit.source === 'gallery' && hit.description ? hit.description : sourceLabel(hit.source)}
        state={hit.kind === 'cape' ? (capeUrl === url ? 'previewing' : null) : skinPreview?.url === url ? 'previewing' : null}
        busy={busy}
        onPreview={() =>
          hit.kind === 'cape'
            ? selectCape(url || null)
            : url && previewSkin({ url, title: hit.title, source: hit.source, variant: hit.variant })
        }
        onWear={() => void wearBrowseHit(hit)}
        onFavorite={canSave ? () => void toggleFavorite(hit.kind, browseHitTarget(hit)) : undefined}
      />
    );
  };

  const renderTabs = (kind: Kind, tab: ListTab) => {
    const counts: Partial<Record<ListTab, number>> =
      kind === 'skin'
        ? { favorites: favoriteSkins.length, saved: librarySkins.length }
        : { favorites: favoriteCapes.length, saved: libraryCapes.length + capes.length };
    return (
      <div className="sk-tabs" role="tablist" aria-label={kind === 'skin' ? 'Skin lists' : 'Cape lists'}>
        {LIST_TABS.map(([id, label]) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={tab === id}
            className={`sk-tab${tab === id ? ' active' : ''}`}
            onClick={() => chooseTab(kind, id)}
          >
            {id === 'favorites' && <StarIcon filled={tab === id} />}
            {label}
            {counts[id] ? <span className="sk-tab-count">{counts[id]}</span> : null}
          </button>
        ))}
      </div>
    );
  };

  const renderBrowse = (kind: Kind) => {
    const isSkin = kind === 'skin';
    const items = isSkin ? skinBrowseItems : capeBrowseItems;
    const loadingList = isSkin ? skinBrowseLoading : capeBrowseLoading;
    const loadingMore = isSkin ? skinBrowseLoadingMore : capeBrowseLoadingMore;
    const error = isSkin ? skinBrowseError : capeBrowseError;
    const hasMore = isSkin ? skinBrowseHasMore : capeBrowseHasMore;
    const page = isSkin ? skinBrowsePage : capeBrowsePage;
    return (
      <>
        <form
          className="sk-search"
          onSubmit={(e) => {
            e.preventDefault();
            void runBrowse(kind);
          }}
        >
          <input
            className="sk-input"
            value={isSkin ? skinBrowseQuery : capeBrowseQuery}
            placeholder={isSkin ? 'Search minecraftskins.com' : 'Search X Client capes'}
            aria-label={isSkin ? 'Search skins' : 'Search capes'}
            onChange={(e) => (isSkin ? setSkinBrowseQuery(e.target.value) : setCapeBrowseQuery(e.target.value))}
          />
          <button type="submit" className="btn btn-primary" disabled={loadingList}>
            {loadingList ? 'Searching…' : 'Search'}
          </button>
        </form>
        {error && <p className="java-modal-error">{error}</p>}
        {loadingList && items.length === 0 ? (
          <EmptyNote title={isSkin ? 'Loading skins…' : 'Loading capes…'} />
        ) : items.length === 0 ? (
          <EmptyNote title="Nothing found" >Try another search.</EmptyNote>
        ) : (
          <>
            <div className="sk-grid">{items.map(browseCard)}</div>
            {hasMore && (
              <div className="sk-more">
                <button
                  type="button"
                  className="btn btn-ghost"
                  disabled={loadingMore || loadingList}
                  onClick={() => void runBrowse(kind, { page: page + 1, append: true })}
                >
                  {loadingMore ? 'Loading…' : 'Load more'}
                </button>
              </div>
            )}
          </>
        )}
      </>
    );
  };

  const filterSaved = (items: CosmeticLibraryItem[]) => {
    const q = savedFilter.trim().toLowerCase();
    return q ? items.filter((i) => i.title.toLowerCase().includes(q)) : items;
  };

  const savedFilterBox = (count: number) =>
    count > 8 ? (
      <input
        className="sk-input sk-filter"
        value={savedFilter}
        placeholder="Filter by name"
        aria-label="Filter saved items by name"
        onChange={(e) => setSavedFilter(e.target.value)}
      />
    ) : null;

  const renderSkinList = () => {
    switch (skinTab) {
      case 'favorites':
        return favoriteSkins.length ? (
          <div className="sk-grid">{favoriteSkins.map(librarySkinCard)}</div>
        ) : (
          <EmptyNote title="No favorite skins yet">
            Tap the star on any skin (in Recent, Saved or Browse) and it stays here, one click to wear.
          </EmptyNote>
        );
      case 'recent':
        return recentSkins.length ? (
          <div className="sk-grid">{recentSkins.map(recentCard)}</div>
        ) : (
          <EmptyNote title="Nothing here yet">Skins you wear show up here.</EmptyNote>
        );
      case 'saved': {
        const shown = filterSaved(librarySkins);
        return librarySkins.length ? (
          <>
            {savedFilterBox(librarySkins.length)}
            {shown.length ? (
              <div className="sk-grid">{shown.map(librarySkinCard)}</div>
            ) : (
              <EmptyNote title="No saved skins match that name" />
            )}
          </>
        ) : (
          <EmptyNote title="No saved skins yet">
            Every skin you wear is saved here automatically. You can also upload a PNG.
          </EmptyNote>
        );
      }
      default:
        return renderBrowse('skin');
    }
  };

  const renderCapeList = () => {
    switch (capeTab) {
      case 'favorites':
        return favoriteCapes.length ? (
          <div className="sk-grid">{favoriteCapes.map(libraryCapeCard)}</div>
        ) : (
          <EmptyNote title="No favorite capes yet">
            Tap the star on a saved cape and it stays here, one click to wear.
          </EmptyNote>
        );
      case 'recent':
        return recentCapes.length ? (
          <div className="sk-grid">{recentCapes.map(recentCard)}</div>
        ) : (
          <EmptyNote title="Nothing here yet">Capes you wear show up here.</EmptyNote>
        );
      case 'saved': {
        const shown = filterSaved(libraryCapes);
        return (
          <>
            {capes.length > 0 && (
              <>
                <div className="sk-section-label">From your Minecraft account</div>
                <div className="sk-grid">
                  {capes.map((cape) => (
                    <ItemCard
                      key={cape.id}
                      art={capeArt(cape.url, cape.alias)}
                      title={cape.alias}
                      sub="Official cape"
                      state={
                        cape.state === 'ACTIVE' && !equippedCape
                          ? 'wearing'
                          : capeUrl === cape.url
                            ? 'previewing'
                            : null
                      }
                      busy={busy}
                      onPreview={() => selectCape(cape.url)}
                      onWear={() => void wearAccountCape(cape)}
                    />
                  ))}
                </div>
                <div className="sk-section-label">Saved capes</div>
              </>
            )}
            {savedFilterBox(libraryCapes.length)}
            {shown.length ? (
              <div className="sk-grid">{shown.map(libraryCapeCard)}</div>
            ) : (
              <EmptyNote title="No saved capes">Add a cape PNG or wear one from Browse.</EmptyNote>
            )}
          </>
        );
      }
      default:
        return renderBrowse('cape');
    }
  };

  return (
    <div className="skins-page">
      <div className="skins-layout sk-layout">
        <section className="skins-preview-card">
          <div className="skins-preview-stage skins-preview-stage-3d">
            {skinUrl ? (
              <SkinViewer3D
                skinUrl={skinUrl}
                capeUrl={capeUrl}
                model={variant}
                backEquipment={viewingElytra ? 'elytra' : 'cape'}
                pose={pose}
                autoSpin={autoSpin}
              />
            ) : (
              <div className="skins-body placeholder">?</div>
            )}
            {(previewingSkin || previewingCape) && <span className="sk-preview-flag">Preview</span>}
            <div className="skins-pose-bar" role="group" aria-label="Preview pose">
              {POSES.map(([id, label]) => (
                <button
                  key={id}
                  type="button"
                  className={`skins-pose-chip${pose === id ? ' active' : ''}`}
                  aria-pressed={pose === id}
                  onClick={() => choosePose(id)}
                >
                  {label}
                </button>
              ))}
              <span className="skins-pose-sep" aria-hidden />
              <button
                type="button"
                className={`skins-pose-chip${autoSpin ? ' active' : ''}`}
                aria-pressed={autoSpin}
                onClick={toggleAutoSpin}
                title="Slowly turn the preview"
              >
                Spin
              </button>
              {capeUrl && (
                <button
                  type="button"
                  className={`skins-pose-chip${viewingElytra ? ' active' : ''}`}
                  aria-pressed={viewingElytra}
                  onClick={() => setShowElytra((v) => !v)}
                  title="Show the cape as an elytra"
                >
                  Elytra
                </button>
              )}
            </div>
          </div>

          <div className="sk-now">
            <div className="sk-now-text">
              <span className="sk-now-label">{previewingSkin ? 'Previewing' : 'Wearing'}</span>
              <strong title={shownSkinTarget?.title}>
                {previewingSkin ? skinPreview?.title : wearingSkin?.title || data?.name || account.name}
              </strong>
              <span className="sk-now-sub">
                {variant === 'slim' ? 'Slim' : 'Classic'} · {capeName ? `${capeName}${previewingCape ? ' (preview)' : ''}` : 'No cape'}
              </span>
              {capeReview.status && (
                <span className={`sk-cape-review is-${capeReview.status}`} title={capeReview.reason || undefined}>
                  {capeReview.status === 'pending' && 'Cape in review: only you can see it until it is approved'}
                  {capeReview.status === 'approved' && 'Cape approved: other X Client players can see it'}
                  {capeReview.status === 'denied' && `Cape denied${capeReview.reason ? `: ${capeReview.reason}` : ''}`}
                  {capeReview.status === 'revoked' && `Cape removed by a moderator${capeReview.reason ? `: ${capeReview.reason}` : ''}`}
                </span>
              )}
            </div>
            {shownSkinTarget && (
              <button
                type="button"
                className={`sk-fav-btn${shownSkinFavorite ? ' on' : ''}`}
                aria-pressed={shownSkinFavorite}
                disabled={busy}
                onClick={() => void toggleFavorite('skin', shownSkinTarget)}
                title={shownSkinFavorite ? 'Remove this skin from favorites' : 'Save this skin to favorites'}
              >
                <StarIcon filled={shownSkinFavorite} />
                {shownSkinFavorite ? 'Favorited' : 'Favorite'}
              </button>
            )}
          </div>

          {(previewingSkin || previewingCape) && (
            <div className="sk-now-actions">
              {previewingSkin && skinPreview && (
                <button
                  type="button"
                  className="btn btn-primary"
                  disabled={busy}
                  onClick={() => void wearSkin({ ...skinPreview, variant })}
                >
                  {busy ? 'Working…' : 'Wear this skin'}
                </button>
              )}
              <button
                type="button"
                className="btn btn-ghost"
                disabled={busy}
                onClick={() => {
                  setSkinPreview(null);
                  selectCape(wornCapeUrl);
                  if (data?.activeSkin?.variant) {
                    setVariant(data.activeSkin.variant.toLowerCase() === 'slim' ? 'slim' : 'classic');
                  }
                }}
              >
                Back to my look
              </button>
            </div>
          )}
        </section>

        <section className="sk-panel" aria-label="Skins and capes">
          <div className="sk-panel-top">
            <div className="skin-model-toggle sk-kind" data-active={panel === 'cape' ? 'cape' : 'skin'} role="tablist" aria-label="Skins or capes">
              <span className="skin-model-thumb" aria-hidden />
              <button type="button" role="tab" className="skin-model-btn" aria-selected={panel === 'skin'} aria-pressed={panel === 'skin'} onClick={() => choosePanel('skin')}>
                Skins
              </button>
              <button type="button" role="tab" className="skin-model-btn" aria-selected={panel === 'cape'} aria-pressed={panel === 'cape'} onClick={() => choosePanel('cape')}>
                Capes
              </button>
            </div>
            <button
              type="button"
              className="btn btn-ghost sk-refresh"
              disabled={loading || busy}
              onClick={() => void refresh()}
              title="Reload your skin and capes from Minecraft"
            >
              {loading ? 'Loading…' : 'Refresh'}
            </button>
          </div>

          {panel === 'skin' ? (
            <div className="sk-toolbar">
              <form
                className="sk-search sk-find"
                onSubmit={(e) => {
                  e.preventDefault();
                  void findSkin();
                }}
              >
                <input
                  className="sk-input"
                  value={findInput}
                  placeholder="Player name or skin link"
                  aria-label="Player name or skin link"
                  autoComplete="off"
                  spellCheck={false}
                  onChange={(e) => setFindInput(e.target.value)}
                />
                <button type="submit" className="btn btn-ghost" disabled={busy || findBusy || !findInput.trim()}>
                  {findBusy ? 'Finding…' : 'Find'}
                </button>
              </form>
              <div className="sk-toolbar-row">
                <div className="skin-model-toggle sk-model" data-active={variant} role="group" aria-label="Arm width">
                  <span className="skin-model-thumb" aria-hidden />
                  <button type="button" className="skin-model-btn" aria-pressed={variant === 'classic'} disabled={busy} onClick={() => setVariant('classic')} title="Wide arms (Steve)">
                    Classic
                  </button>
                  <button type="button" className="skin-model-btn" aria-pressed={variant === 'slim'} disabled={busy} onClick={() => setVariant('slim')} title="Thin arms (Alex)">
                    Slim
                  </button>
                </div>
                <button
                  type="button"
                  className="btn btn-primary"
                  disabled={busy || !window.xclient?.uploadSkin}
                  onClick={() => void uploadFile('skin')}
                >
                  Upload PNG
                </button>
                <button
                  type="button"
                  className="btn btn-ghost"
                  disabled={busy}
                  title="Go back to the default Minecraft skin"
                  onClick={() => {
                    rememberEquipped('skin', null);
                    void run(() => window.xclient!.resetSkin(), 'Skin reset to default');
                  }}
                >
                  Default skin
                </button>
              </div>
            </div>
          ) : (
            <div className="sk-toolbar">
              <div className="sk-toolbar-row">
                <button type="button" className="btn btn-primary" disabled={busy} onClick={() => void uploadFile('cape')}>
                  Add cape PNG
                </button>
                <button
                  type="button"
                  className="btn btn-ghost"
                  disabled={busy || (!data?.activeCape && !capeUrl && !equippedCape)}
                  onClick={() => void hideCape()}
                >
                  Hide cape
                </button>
              </div>
            </div>
          )}

          {renderTabs(panel, panel === 'skin' ? skinTab : capeTab)}

          <div className="sk-body" role="tabpanel">
            {loading && panel === 'cape' && capeTab === 'saved' && capes.length === 0 ? (
              <EmptyNote title="Loading…" />
            ) : panel === 'skin' ? (
              renderSkinList()
            ) : (
              renderCapeList()
            )}
          </div>
        </section>
      </div>
    </div>
  );
}
