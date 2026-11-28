import type { ModVersionCheck, ModVersionRow } from '../types/xclient';

type Props = {
  from: string;
  to: string;
  check: ModVersionCheck | null;
  busy: boolean;
  /** Progress / result line shown while updating. */
  note?: string | null;
  onUpdate: () => void;
  onSwitchOnly: () => void;
  onCancel: () => void;
};

const STATUS_LABEL: Record<ModVersionRow['status'], string> = {
  update: 'Update available',
  current: 'Already fits',
  missing: 'No build yet',
  unknown: 'Not on Modrinth',
};

/**
 * Asked when the Minecraft version changes on a profile with mods: bring the mods along (download the builds
 * for the new version and delete the outdated jars) or switch without touching them.
 */
export function VersionSwitchModal({ from, to, check, busy, note, onUpdate, onSwitchOnly, onCancel }: Props) {
  const mods = check?.mods || [];
  const summary = check?.summary;
  const updates = summary?.update ?? 0;
  const missing = summary?.missing ?? 0;
  const order: ModVersionRow['status'][] = ['update', 'missing', 'unknown', 'current'];
  const sorted = [...mods].sort((a, b) => order.indexOf(a.status) - order.indexOf(b.status));

  return (
    <div className="java-modal-backdrop" role="presentation" onClick={busy ? undefined : onCancel}>
      <div
        className="java-modal version-switch-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="version-switch-title"
        onClick={(e) => e.stopPropagation()}
      >
        <h2 id="version-switch-title">Bring your mods to {to}?</h2>
        <p>
          You're switching this profile from Minecraft <strong>{from}</strong> to <strong>{to}</strong>. Your
          playtime stays with the profile.
        </p>

        {!check && <p className="version-switch-note">Checking Modrinth for {to} versions of your mods…</p>}

        {check && !check.ok && (
          <p className="java-modal-error">
            Couldn't reach Modrinth{check.message ? ` (${check.message})` : ''}. You can still switch and update mods
            later.
          </p>
        )}

        {check?.ok && (
          <>
            <p className="version-switch-note">
              {updates > 0
                ? `${updates} mod${updates === 1 ? ' has' : 's have'} a ${to} version. Updating downloads them and deletes the old ${from} files.`
                : `No mod updates needed for ${to}.`}
              {missing > 0 &&
                ` ${missing} mod${missing === 1 ? " doesn't" : " don't"} have a ${to} build yet and will be turned off so the game still starts.`}
            </p>
            {sorted.length > 0 && (
              <ul className="version-switch-list">
                {sorted.map((m) => (
                  <li key={m.id} className={`version-switch-row is-${m.status}`}>
                    <span className="version-switch-title" title={m.fromFile || undefined}>
                      {m.title}
                    </span>
                    <span className="version-switch-status">
                      {m.status === 'update' && m.toVersion ? `→ ${m.toVersion}` : STATUS_LABEL[m.status]}
                    </span>
                  </li>
                ))}
              </ul>
            )}
          </>
        )}

        {note && <p className="version-switch-note" aria-live="polite">{note}</p>}

        <div className="java-modal-actions">
          <button type="button" className="btn btn-ghost" onClick={onCancel} disabled={busy}>
            Cancel
          </button>
          <button type="button" className="btn btn-ghost" onClick={onSwitchOnly} disabled={busy}>
            Switch only
          </button>
          <button
            type="button"
            className="btn btn-primary"
            onClick={onUpdate}
            disabled={busy || !check?.ok || (updates === 0 && missing === 0)}
          >
            {busy ? 'Updating…' : `Update mods & switch`}
          </button>
        </div>
      </div>
    </div>
  );
}
