import { useCallback, useEffect, useMemo, useState } from 'react';
import type { ScreenshotInfo } from '../types/xclient';

type Props = {
  onStatus?: (message: string) => void;
};

const dayFmt = new Intl.DateTimeFormat(undefined, {
  weekday: 'long',
  month: 'long',
  day: 'numeric',
  year: 'numeric',
});
const timeFmt = new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit' });
const fullFmt = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' });

function dayKey(ms: number) {
  const d = new Date(ms);
  return `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`;
}

function dayLabel(ms: number) {
  const today = new Date();
  if (dayKey(ms) === dayKey(today.getTime())) return 'Today';
  const yesterday = new Date(today);
  yesterday.setDate(today.getDate() - 1);
  if (dayKey(ms) === dayKey(yesterday.getTime())) return 'Yesterday';
  return dayFmt.format(ms);
}

const monthFmt = new Intl.DateTimeFormat(undefined, { month: 'long' });

function monthName(month: number) {
  return monthFmt.format(new Date(2000, month, 1));
}

/** Where we are: the top level, a past year, or one month (of this year or a past one). */
type FolderPath = { year?: number; month?: number };

type Folder = {
  key: string;
  label: string;
  sub: string;
  path: FolderPath;
  covers: ScreenshotInfo[];
  count: number;
};

function folderFor(label: string, sub: string, path: FolderPath, items: ScreenshotInfo[]): Folder {
  return {
    key: `${path.year}-${path.month ?? 'y'}`,
    label,
    sub,
    path,
    covers: items.slice(0, 4),
    count: items.length,
  };
}

function formatSize(bytes: number) {
  if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function ScreenshotsView({ onStatus }: Props) {
  const [shots, setShots] = useState<ScreenshotInfo[]>([]);
  const [dir, setDir] = useState('');
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [viewing, setViewing] = useState<number | null>(null);
  const [path, setPath] = useState<FolderPath>({});

  const refresh = useCallback(async () => {
    const res = await window.xclient?.listScreenshots?.();
    setLoading(false);
    if (!res) return;
    setDir(res.dir);
    setShots(res.shots);
    setError(res.ok ? '' : res.message || 'Could not read the screenshots folder');
  }, []);

  useEffect(() => {
    void refresh();
    const off = window.xclient?.onScreenshotsChanged?.(() => void refresh());
    window.addEventListener('focus', refresh);
    return () => {
      off?.();
      window.removeEventListener('focus', refresh);
    };
  }, [refresh]);

  /**
   * Finished months become folders, and finished years become folders of months.
   * The current month stays loose at the top level.
   */
  const { visible, folders } = useMemo(() => {
    const now = new Date();
    const thisYear = now.getFullYear();
    const thisMonth = now.getMonth();
    const byYear = new Map<number, Map<number, ScreenshotInfo[]>>();
    for (const shot of shots) {
      const d = new Date(shot.takenAt);
      const months = byYear.get(d.getFullYear()) ?? new Map<number, ScreenshotInfo[]>();
      byYear.set(d.getFullYear(), months);
      const list = months.get(d.getMonth()) ?? [];
      list.push(shot);
      months.set(d.getMonth(), list);
    }
    const plural = (n: number) => `${n} screenshot${n === 1 ? '' : 's'}`;
    const monthFolders = (year: number, skipMonth?: number) =>
      [...(byYear.get(year) ?? new Map<number, ScreenshotInfo[]>()).entries()]
        .filter(([m]) => m !== skipMonth)
        .sort((a, b) => b[0] - a[0])
        .map(([m, items]) => folderFor(monthName(m), plural(items.length), { year, month: m }, items));

    if (path.year != null && path.month != null) {
      return { visible: byYear.get(path.year)?.get(path.month) ?? [], folders: [] as Folder[] };
    }
    if (path.year != null) {
      return { visible: [] as ScreenshotInfo[], folders: monthFolders(path.year) };
    }
    const yearFolders = [...byYear.entries()]
      .filter(([y]) => y !== thisYear)
      .sort((a, b) => b[0] - a[0])
      .map(([y, months]) => {
        const items = [...months.values()].flat().sort((a, b) => b.takenAt - a.takenAt);
        const n = months.size;
        return folderFor(String(y), `${n} month${n === 1 ? '' : 's'} · ${plural(items.length)}`, { year: y }, items);
      });
    return {
      visible: byYear.get(thisYear)?.get(thisMonth) ?? [],
      folders: [...monthFolders(thisYear, thisMonth), ...yearFolders],
    };
  }, [shots, path]);

  const groups = useMemo(() => {
    const out: Array<{ key: string; label: string; items: Array<{ shot: ScreenshotInfo; index: number }> }> = [];
    visible.forEach((shot, index) => {
      const key = dayKey(shot.takenAt);
      let group = out[out.length - 1];
      if (!group || group.key !== key) {
        group = { key, label: dayLabel(shot.takenAt), items: [] };
        out.push(group);
      }
      group.items.push({ shot, index });
    });
    return out;
  }, [visible]);

  // Lightbox keyboard: ←/→ step through shots, Esc closes
  useEffect(() => {
    if (viewing === null) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setViewing(null);
      else if (e.key === 'ArrowLeft') setViewing((i) => (i === null ? i : Math.max(0, i - 1)));
      else if (e.key === 'ArrowRight')
        setViewing((i) => (i === null ? i : Math.min(visible.length - 1, i + 1)));
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [viewing, visible.length]);

  useEffect(() => {
    if (viewing !== null && viewing >= visible.length) setViewing(visible.length ? visible.length - 1 : null);
  }, [viewing, visible.length]);

  const openFolder = async () => {
    const res = await window.xclient?.openScreenshotsFolder?.();
    if (res) onStatus?.(res.message);
  };

  const current = viewing !== null ? visible[viewing] : null;
  const thisYear = new Date().getFullYear();
  const crumbs: Array<{ label: string; path: FolderPath }> = [{ label: 'Screenshots', path: {} }];
  if (path.year != null && (path.year !== thisYear || path.month == null)) {
    crumbs.push({ label: String(path.year), path: { year: path.year } });
  }
  if (path.year != null && path.month != null) {
    crumbs.push({ label: monthName(path.month), path });
  }
  const atTop = path.year == null;

  return (
    <div className="shots-page">
      <header className="shots-head">
        <div>
          <p>
            Press F2 in-game to take one. They save to your X Client screenshots folder and show up
            here right away.
          </p>
          {dir && (
            <code className="shots-dir" title={dir}>
              {dir}
            </code>
          )}
        </div>
        <div className="shots-head-actions">
          <span className="shots-count">
            {shots.length} screenshot{shots.length === 1 ? '' : 's'}
          </span>
          <button type="button" className="btn btn-ghost" onClick={() => void refresh()}>
            Refresh
          </button>
          <button type="button" className="btn btn-primary" onClick={() => void openFolder()}>
            Open folder
          </button>
        </div>
      </header>

      {error && <div className="shots-error">{error}</div>}

      {!loading && !error && shots.length === 0 && (
        <div className="shots-empty">
          <strong>No screenshots yet</strong>
          <span>Launch Minecraft and press F2. New shots appear here automatically.</span>
        </div>
      )}

      {!atTop && (
        <nav className="shots-crumbs" aria-label="Folder">
          {crumbs.map((c, i) =>
            i === crumbs.length - 1 ? (
              <strong key={c.label}>{c.label}</strong>
            ) : (
              <span key={c.label}>
                <button
                  type="button"
                  className="shots-crumb"
                  onClick={() => {
                    setViewing(null);
                    setPath(c.path);
                  }}
                >
                  {c.label}
                </button>
                <span className="shots-crumb-sep" aria-hidden>
                  /
                </span>
              </span>
            ),
          )}
        </nav>
      )}

      {atTop && visible.length > 0 && folders.length > 0 && <h3 className="shots-section-label">This month</h3>}

      {groups.map((group) => (
        <section key={group.key} className="shots-day">
          <h3 className="shots-day-label">
            {group.label}
            <span>{group.items.length}</span>
          </h3>
          <div className="shots-grid">
            {group.items.map(({ shot, index }) => (
              <button
                key={shot.name}
                type="button"
                className="shots-card"
                onClick={() => setViewing(index)}
                title={shot.name}
              >
                <img src={shot.url} alt={shot.name} loading="lazy" decoding="async" />
                <span className="shots-card-meta">
                  <span>{timeFmt.format(shot.takenAt)}</span>
                  <span>{formatSize(shot.size)}</span>
                </span>
              </button>
            ))}
          </div>
        </section>
      ))}

      {folders.length > 0 && (
        <section className="shots-folders-section">
          {atTop && visible.length > 0 && <h3 className="shots-section-label">Earlier</h3>}
          <div className="shots-folders">
            {folders.map((folder) => (
              <button
                key={folder.key}
                type="button"
                className={`shots-folder${folder.path.month == null ? ' shots-folder-year' : ''}`}
                onClick={() => {
                  setViewing(null);
                  setPath(folder.path);
                }}
              >
                <span className="shots-folder-covers" aria-hidden>
                  {folder.covers.map((shot) => (
                    <img key={shot.name} src={shot.url} alt="" loading="lazy" decoding="async" />
                  ))}
                </span>
                <span className="shots-folder-meta">
                  <strong>{folder.label}</strong>
                  <span>{folder.sub}</span>
                </span>
              </button>
            ))}
          </div>
        </section>
      )}

      {current && viewing !== null && (
        <div className="shots-lightbox" role="dialog" aria-label={current.name} onClick={() => setViewing(null)}>
          <div className="shots-lightbox-inner" onClick={(e) => e.stopPropagation()}>
            <img src={current.url} alt={current.name} />
            <div className="shots-lightbox-bar">
              <div className="shots-lightbox-info">
                <strong>{fullFmt.format(current.takenAt)}</strong>
                <span>
                  {current.name} · {formatSize(current.size)}
                </span>
              </div>
              <div className="shots-lightbox-actions">
                <button
                  type="button"
                  className="btn btn-ghost"
                  disabled={viewing === 0}
                  onClick={() => setViewing(viewing - 1)}
                  aria-label="Newer screenshot"
                >
                  ‹
                </button>
                <button
                  type="button"
                  className="btn btn-ghost"
                  disabled={viewing === visible.length - 1}
                  onClick={() => setViewing(viewing + 1)}
                  aria-label="Older screenshot"
                >
                  ›
                </button>
                <button
                  type="button"
                  className="btn btn-ghost"
                  onClick={() => void window.xclient?.revealScreenshot?.(current.name)}
                >
                  Show in folder
                </button>
                <button
                  type="button"
                  className="btn btn-ghost"
                  onClick={() => void window.xclient?.openScreenshot?.(current.name)}
                >
                  Open
                </button>
                <button type="button" className="btn btn-primary" onClick={() => setViewing(null)}>
                  Close
                </button>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
