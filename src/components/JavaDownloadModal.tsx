import { useEffect, useState } from 'react';
import type { JavaInstallProgress } from '../types/xclient';

type Props = {
  open: boolean;
  label: string;
  major: number;
  mcVersion: string;
  installing: boolean;
  progress: JavaInstallProgress | null;
  error: string | null;
  onConfirm: () => void;
  onCancel: () => void;
};

export function JavaDownloadModal({
  open,
  label,
  major,
  mcVersion,
  installing,
  progress,
  error,
  onConfirm,
  onCancel,
}: Props) {
  const [visible, setVisible] = useState(open);

  useEffect(() => {
    setVisible(open);
  }, [open]);

  if (!visible) return null;

  const percent = Math.max(0, Math.min(100, progress?.percent ?? 0));

  return (
    <div className="java-modal-backdrop" role="presentation" onClick={installing ? undefined : onCancel}>
      <div
        className="java-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="java-modal-title"
        onClick={(e) => e.stopPropagation()}
      >
        <h2 id="java-modal-title">{installing ? `Downloading ${label}` : `Download ${label}?`}</h2>
        <p>
          Minecraft <strong>{mcVersion}</strong> needs <strong>{label}</strong> (Java {major}).
          X Client can install it just for you, in your AppData folder. Nothing system-wide.
        </p>

        {installing && (
          <div className="java-modal-progress" aria-live="polite">
            <div className="java-modal-bar">
              <div className="java-modal-bar-fill" style={{ width: `${percent}%` }} />
            </div>
            <div className="java-modal-progress-meta">
              <span>{progress?.message || 'Preparing…'}</span>
              <span>{percent}%</span>
            </div>
          </div>
        )}

        {error && <p className="java-modal-error">{error}</p>}

        <div className="java-modal-actions">
          {!installing && (
            <>
              <button type="button" className="btn btn-ghost" onClick={onCancel}>
                Not now
              </button>
              <button type="button" className="btn btn-primary" onClick={onConfirm}>
                Download {label}
              </button>
            </>
          )}
          {installing && (
            <button type="button" className="btn btn-ghost" disabled>
              Please wait…
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
