import { useMemo, useState } from 'react';
import type { IncompatibleFix, IncompatibleModsInfo, MsProfile } from '../types/xclient';
import { BrandLogo } from './BrandLogo';

type Props = {
  info: IncompatibleModsInfo;
  account?: MsProfile | null;
  onClose: () => void;
  onDisable: (mods: IncompatibleModsInfo['mods']) => void;
  onInstallFixes?: (fixes: IncompatibleFix[]) => Promise<void> | void;
  onOpenLogs: () => void;
};

export function IncompatibleModsModal({
  info,
  account,
  onClose,
  onDisable,
  onInstallFixes,
  onOpenLogs,
}: Props) {
  const [copied, setCopied] = useState(false);
  const [installing, setInstalling] = useState(false);
  const issues = useMemo(
    () => (info.issues?.length ? info.issues : info.mods.map((mod) => ({ ...mod, reason: '' }))),
    [info.issues, info.mods],
  );
  const fixes = useMemo(() => info.fixes || [], [info.fixes]);
  const canInstall = fixes.length > 0 && typeof onInstallFixes === 'function';
  const hasUpdates = fixes.some((fix) => fix.kind === 'update');

  const report = useMemo(() => {
    const lines = [
      info.title || 'Incompatible mods',
      info.subtitle || '',
      '',
      ...issues.map((issue) => {
        const name = `${issue.title}${issue.version ? ` ${issue.version}` : ''}`;
        return issue.reason ? `${name}: ${issue.reason}` : name;
      }),
      ...(fixes.length
        ? ['', 'Suggested fix', ...fixes.map((fix) => `${fix.kind === 'update' ? 'Update' : 'Install'} ${fix.label}`)]
        : []),
      account?.name ? `\nAccount: ${account.name}` : '',
    ];
    return lines.filter((line) => line !== undefined).join('\n').trim();
  }, [account?.name, fixes, info.subtitle, info.title, issues]);

  const copyInfo = async () => {
    try {
      await navigator.clipboard.writeText(info.detail || report);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    } catch {
      /* ignore */
    }
  };

  const handleInstall = async () => {
    if (!canInstall || installing) return;
    setInstalling(true);
    try {
      await onInstallFixes?.(fixes);
    } finally {
      setInstalling(false);
    }
  };

  return (
    <div className="incompat-scrim" role="presentation">
      <div
        className="incompat-stage"
        role="dialog"
        aria-labelledby="incompatTitle"
        aria-modal="true"
      >
        <header className="incompat-head">
          <BrandLogo className="incompat-logo" size={56} />
          <div>
            <p className="incompat-kicker">X Client</p>
            <h2 id="incompatTitle">{info.title || 'Incompatible mods'}</h2>
            <p className="incompat-sub">
              {info.subtitle ||
                'Minecraft closed before the world loaded. These mods cannot run together.'}
            </p>
          </div>
          <button type="button" className="incompat-x" onClick={onClose} aria-label="Close">
            ×
          </button>
        </header>

        {fixes.length > 0 && (
          <section className="incompat-block" aria-label="Suggested fix">
            <h3>{hasUpdates ? 'Fix these' : 'Add these'}</h3>
            <ul className="incompat-fixes">
              {fixes.map((fix) => (
                <li key={fix.modId}>
                  <span>{fix.kind === 'update' ? 'Update' : 'Install'}</span>
                  <strong>{fix.kind === 'update' ? fix.label.replace(/\s+\S+\s+or later$/, '') : fix.modId}</strong>
                  {fix.version ? <em>{fix.version} or later</em> : null}
                </li>
              ))}
            </ul>
          </section>
        )}

        {issues.length > 0 && (
          <section className="incompat-block" aria-label="Mods that failed">
            <h3>What failed</h3>
            <ul className="incompat-issues">
              {issues.map((issue) => (
                <li key={`${issue.slug || issue.title}-${issue.version || ''}`}>
                  <span className="incompat-mark" aria-hidden>
                    !
                  </span>
                  <div>
                    <div className="incompat-issue-name">
                      <strong>{issue.title}</strong>
                      {issue.version ? <em>{issue.version}</em> : null}
                      {issue.slug ? <code>{issue.slug}</code> : null}
                    </div>
                    {issue.reason ? <p>{issue.reason}</p> : null}
                  </div>
                </li>
              ))}
            </ul>
          </section>
        )}

        <footer className="incompat-actions">
          {canInstall && (
            <button
              type="button"
              className="incompat-primary"
              disabled={installing}
              onClick={() => void handleInstall()}
            >
              {installing ? 'Installing…' : hasUpdates ? 'Fix mods' : 'Install missing mods'}
            </button>
          )}
          {info.mods.length > 0 && (
            <button
              type="button"
              className={canInstall ? 'incompat-secondary' : 'incompat-primary'}
              onClick={() => onDisable(info.mods)}
              disabled={installing}
            >
              Disable problem mods
            </button>
          )}
          <button type="button" className="incompat-secondary" onClick={() => void copyInfo()}>
            {copied ? 'Copied' : 'Copy report'}
          </button>
          <button type="button" className="incompat-ghost" onClick={onOpenLogs}>
            Logs
          </button>
          <button type="button" className="incompat-ghost" onClick={onClose} disabled={installing}>
            Close
          </button>
        </footer>
      </div>
    </div>
  );
}
