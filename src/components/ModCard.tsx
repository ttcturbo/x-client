import type { CSSProperties } from 'react';
import { formatDownloads, type CatalogMod } from '../data/curatedMods';

type Props = {
  mod: CatalogMod;
  installed: boolean;
  onInstall: () => void;
  onUninstall: () => void;
  onOpen?: () => void;
  style?: CSSProperties;
};

const SOURCE_TAG: Record<string, string> = {
  modrinth: 'mr',
  curseforge: 'cf',
  fabric: 'fb',
  local: 'local',
};

export function ModCard({ mod, installed, onInstall, onUninstall, onOpen, style }: Props) {
  const initial = mod.title.charAt(0).toUpperCase();

  return (
    <article
      className={`mod-card${onOpen ? ' clickable' : ''}`}
      style={style}
      onClick={onOpen}
      onKeyDown={
        onOpen
          ? (e) => {
              if (e.key === 'Enter' || e.key === ' ') {
                e.preventDefault();
                onOpen();
              }
            }
          : undefined
      }
      role={onOpen ? 'button' : undefined}
      tabIndex={onOpen ? 0 : undefined}
    >
      <div className="mod-card-top">
        {mod.iconUrl ? (
          <img className="mod-icon" src={mod.iconUrl} alt="" width={52} height={52} loading="lazy" />
        ) : (
          <div className="mod-icon placeholder" aria-hidden>
            {initial}
          </div>
        )}
        <div className="mod-meta">
          <h3 title={mod.title}>{mod.title}</h3>
          <p title={mod.description}>{mod.description}</p>
        </div>
      </div>

      <div className="mod-tags">
        <span className={`tag ${SOURCE_TAG[mod.source] ?? ''}`}>{mod.source}</span>
        {mod.kind === 'resourcepack' ? (
          <span className="tag">resource pack</span>
        ) : (
          <span className="tag">client · {mod.clientSide}</span>
        )}
        {mod.loaders.slice(0, 2).map((l) => (
          <span className="tag" key={l}>
            {l}
          </span>
        ))}
      </div>

      <div className="mod-foot">
        <span className="mod-stats">{formatDownloads(mod.downloads)} downloads</span>
        {installed ? (
          <button
            type="button"
            className="btn btn-primary installed"
            onClick={(e) => {
              e.stopPropagation();
              onUninstall();
            }}
          >
            Installed ✓
          </button>
        ) : (
          <button
            type="button"
            className="btn btn-primary"
            onClick={(e) => {
              e.stopPropagation();
              onInstall();
            }}
          >
            Install
          </button>
        )}
      </div>
    </article>
  );
}
