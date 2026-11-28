import { useEffect, useState } from 'react';
import { formatDownloads, type CatalogMod } from '../data/curatedMods';
import { fetchModrinthProject, modrinthProjectKey, type ModrinthProject } from '../data/modrinth';

type Props = {
  mod: CatalogMod;
  installed: boolean;
  onClose: () => void;
  onInstall: () => void;
  onUninstall: () => void;
};

function plainBody(md: string) {
  return md
    .replace(/```[\s\S]*?```/g, '')
    .replace(/!\[[^\]]*]\([^)]+\)/g, '')
    .replace(/\[([^\]]+)]\([^)]+\)/g, '$1')
    .replace(/^#{1,6}\s+/gm, '')
    .replace(/[*_~`>]/g, '')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
}

export function ModDetail({ mod, installed, onClose, onInstall, onUninstall }: Props) {
  const [project, setProject] = useState<ModrinthProject | null>(null);
  const [loading, setLoading] = useState(true);
  const [lightbox, setLightbox] = useState<string | null>(null);

  const projectKey = modrinthProjectKey(mod);
  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setProject(null);
    void fetchModrinthProject(projectKey).then((next) => {
      if (!cancelled) {
        setProject(next);
        setLoading(false);
      }
    });
    return () => {
      cancelled = true;
    };
  }, [projectKey]);

  const gallery = (project?.gallery || []).filter((img) => img.url);
  const featured = gallery.filter((img) => img.featured);
  const shots = featured.length ? [...featured, ...gallery.filter((img) => !img.featured)] : gallery;
  const body = project?.body ? plainBody(project.body) : '';
  const loaders = project?.loaders?.length ? project.loaders : mod.loaders;
  const versions = project?.game_versions?.slice(-8).reverse() || mod.versions.slice(0, 8);

  return (
    <div className="mod-detail-backdrop" role="presentation" onClick={onClose}>
      <div
        className="mod-detail"
        role="dialog"
        aria-labelledby="mod-detail-title"
        onClick={(e) => e.stopPropagation()}
      >
        <header className="mod-detail-head">
          {mod.iconUrl || project?.icon_url ? (
            <img src={project?.icon_url || mod.iconUrl} alt="" width={56} height={56} />
          ) : (
            <div className="mod-icon placeholder" aria-hidden>
              {mod.title.charAt(0).toUpperCase()}
            </div>
          )}
          <div>
            <h2 id="mod-detail-title">{project?.title || mod.title}</h2>
            <p>
              {mod.author ? `by ${mod.author}` : mod.source}
              {project?.downloads != null
                ? ` · ${formatDownloads(project.downloads)} downloads`
                : ` · ${formatDownloads(mod.downloads)} downloads`}
              {mod.kind === 'resourcepack' ? ' · resource pack' : ''}
            </p>
          </div>
          <button type="button" className="btn btn-ghost" onClick={onClose}>
            Close
          </button>
        </header>

        {shots.length > 0 && (
          <div className="mod-detail-gallery">
            {shots.slice(0, 8).map((img) => (
              <button
                key={img.url}
                type="button"
                className="mod-detail-shot"
                onClick={() => setLightbox(img.url)}
                title={img.title || 'Screenshot'}
              >
                <img src={img.url} alt={img.title || ''} loading="lazy" />
              </button>
            ))}
          </div>
        )}

        {loading && shots.length === 0 && <p className="mod-detail-copy">Loading screenshots…</p>}

        <p className="mod-detail-copy">{project?.description || mod.description}</p>

        {body && body !== (project?.description || '') && (
          <p className="mod-detail-body">{body.slice(0, 1400)}{body.length > 1400 ? '…' : ''}</p>
        )}

        <div className="mod-tags">
          {loaders.slice(0, 4).map((l) => (
            <span className="tag" key={l}>
              {l}
            </span>
          ))}
          {versions.slice(0, 6).map((v) => (
            <span className="tag" key={v}>
              {v}
            </span>
          ))}
          {project?.license?.id && <span className="tag">{project.license.id}</span>}
        </div>

        <div className="mod-detail-actions">
          {installed ? (
            <button type="button" className="btn btn-primary" onClick={onUninstall}>
              Installed ✓
            </button>
          ) : (
            <button type="button" className="btn btn-primary" onClick={onInstall}>
              Install
            </button>
          )}
        </div>
      </div>

      {lightbox && (
        <button type="button" className="mod-detail-lightbox" onClick={() => setLightbox(null)}>
          <img src={lightbox} alt="" />
        </button>
      )}
    </div>
  );
}
