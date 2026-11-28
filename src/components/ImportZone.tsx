import { useMemo, useRef, useState } from 'react';
import type { CatalogMod } from '../data/curatedMods';
import type { InstalledItem, LocalFileInput } from '../hooks/useLibrary';
import { ModDetail } from './ModDetail';

type Kind = 'mod' | 'resourcepack' | 'modpack';

type Props = {
  kind: Kind;
  title: string;
  subtitle: string;
  accept: string;
  items: InstalledItem[];
  onAdd: (file: LocalFileInput, kind: Kind) => void;
  onRemove: (id: string) => void;
  onToggleEnabled?: (id: string) => void;
  showList?: boolean;
  query?: string;
};

function acceptToFilters(accept: string): Array<{ name: string; extensions: string[] }> {
  const exts = accept
    .split(',')
    .map((s) => s.trim().replace(/^\./, ''))
    .filter(Boolean);
  const hasMrpack = exts.includes('mrpack');
  const hasZip = exts.includes('zip');
  if (hasMrpack || (hasZip && hasMrpack)) {
    return [
      { name: 'Mod packs', extensions: exts.length ? exts : ['mrpack', 'zip'] },
      { name: 'Modrinth (.mrpack)', extensions: ['mrpack'] },
      { name: 'CurseForge / Prism / zip', extensions: ['zip'] },
    ];
  }
  return [{ name: 'Files', extensions: exts.length ? exts : ['*'] }];
}

export function ImportZone({
  kind,
  title,
  subtitle,
  accept,
  items,
  onAdd,
  onRemove,
  onToggleEnabled,
  showList = true,
  query = '',
}: Props) {
  const inputRef = useRef<HTMLInputElement>(null);
  const [drag, setDrag] = useState(false);
  const [open, setOpen] = useState<InstalledItem | null>(null);
  const q = query.trim().toLowerCase();
  const visible = useMemo(
    () =>
      items.filter((item) => {
        if (!q) return true;
        return [item.title, item.description, item.fileName, item.source]
          .filter(Boolean)
          .join(' ')
          .toLowerCase()
          .includes(q);
      }),
    [items, q],
  );

  const handleBrowserFiles = (files: FileList | null) => {
    if (!files) return;
    Array.from(files).forEach((f) => {
      // Electron File objects expose an absolute path, required so launch can copy/install
      const filePath = (f as File & { path?: string }).path;
      onAdd({ name: f.name, size: f.size, path: filePath }, kind);
    });
  };

  const openPicker = async () => {
    if (window.xclient?.pickFiles) {
      const picked = await window.xclient.pickFiles({
        title,
        filters: acceptToFilters(accept),
      });
      picked.forEach((f) => onAdd({ name: f.name, size: f.size, path: f.path }, kind));
      return;
    }
    inputRef.current?.click();
  };

  return (
    <div>
      <div
        className={`drop-zone${drag ? ' drag' : ''}`}
        onDragOver={(e) => {
          e.preventDefault();
          setDrag(true);
        }}
        onDragLeave={() => setDrag(false)}
        onDrop={(e) => {
          e.preventDefault();
          setDrag(false);
          handleBrowserFiles(e.dataTransfer.files);
        }}
      >
        <h3>{title}</h3>
        <p>{subtitle}</p>
        <div className="import-actions">
          <button type="button" className="btn btn-primary" onClick={() => void openPicker()}>
            Add files
          </button>
        </div>
        <input
          ref={inputRef}
          type="file"
          accept={accept}
          multiple
          hidden
          onChange={(e) => {
            handleBrowserFiles(e.target.files);
            e.target.value = '';
          }}
        />
      </div>

      {showList &&
        (items.length === 0 ? (
          <div className="empty">
            Nothing on this profile yet. Drop your own {kind.replace('pack', ' pack')}s here.
            They only show on the profile you add them to.
          </div>
        ) : visible.length === 0 ? (
          <div className="empty">Nothing matches “{query.trim()}”.</div>
        ) : (
          <div className="library-list">
            {visible.map((item) => {
              const enabled = item.enabled !== false;
              return (
                <div
                  className={`lib-row clickable${enabled ? '' : ' disabled'}`}
                  key={item.id}
                  onClick={() => setOpen(item)}
                >
                  <div className="mod-icon placeholder" aria-hidden>
                    {item.title.charAt(0).toUpperCase()}
                  </div>
                  <div className="lib-info">
                    <strong>{item.title}</strong>
                    <span>
                      {enabled ? 'Enabled' : 'Disabled'} ·{' '}
                      {item.filePath
                        ? item.fileName ?? item.source
                        : `${item.fileName ?? item.source} · missing path, re-add it with Add files`}{' '}
                      · {item.version} · {new Date(item.addedAt).toLocaleDateString()}
                    </span>
                  </div>
                  {onToggleEnabled && (
                    <button
                      type="button"
                      className={`btn ${enabled ? 'btn-ghost' : 'btn-primary'}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        onToggleEnabled(item.id);
                      }}
                      aria-pressed={enabled}
                    >
                      {enabled ? 'Disable' : 'Enable'}
                    </button>
                  )}
                  <button
                    type="button"
                    className="btn btn-danger"
                    onClick={(e) => {
                      e.stopPropagation();
                      onRemove(item.id);
                    }}
                  >
                    Remove
                  </button>
                </div>
              );
            })}
          </div>
        ))}
      {open && (
        <ModDetail
          mod={
            {
              id: open.id,
              slug: open.id.replace(/^(mrrp-|mr-|cf-|fb-)/, ''),
              title: open.title,
              description: open.description || '',
              source: open.source,
              categories: [],
              iconUrl: open.iconUrl,
              downloads: 0,
              versions: open.version ? [open.version] : [],
              loaders: open.loader ? [open.loader] : [],
              clientSide: 'optional',
              kind: open.kind === 'resourcepack' ? 'resourcepack' : 'mod',
            } satisfies CatalogMod
          }
          installed
          onClose={() => setOpen(null)}
          onInstall={() => undefined}
          onUninstall={() => {
            onRemove(open.id);
            setOpen(null);
          }}
        />
      )}
    </div>
  );
}
