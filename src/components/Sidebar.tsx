import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { BrandLogo } from './BrandLogo';
import { PlayPeek } from './PlayPeek';
import { TotemNavIcon } from './TotemNavIcon';
import type { MsProfile } from '../types/xclient';

type NavId = 'play' | 'logs' | 'browse' | 'library' | 'packs' | 'resources' | 'shaders' | 'skins' | 'totems' | 'screenshots' | 'settings' | 'about';

type LibraryActionKind = 'mods' | 'resourcepacks';
type LibraryActionMode = 'export' | 'share';

type Props = {
  active: NavId;
  onNavigate: (id: NavId) => void;
  account: MsProfile | null;
  accounts?: MsProfile[];
  accountLoading?: boolean;
  onLogin: () => void;
  onLogout: () => void;
  onSwitchAccount?: (uuid: string) => void;
  onRemoveAccount?: (uuid: string) => void;
  /** Launch as this saved account (alongside the running game when one is open). */
  onPlayAccount?: (uuid: string) => void;
  gameRunning?: boolean;
  isPlaying?: (uuid: string) => boolean;
  playDisabled?: boolean;
  onLibraryAction?: (kind: LibraryActionKind, mode: LibraryActionMode) => void;
};

function accountAvatarUrl(account: MsProfile): string | null {
  const id = account.uuid?.replace(/-/g, '');
  if (id) return `https://mc-heads.net/avatar/${id}/64`;
  if (account.skinUrl && !/textures\.minecraft\.net/i.test(account.skinUrl)) {
    return account.skinUrl;
  }
  return null;
}

const ICONS: Record<NavId, ReactNode> = {
  play: (
    <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden>
      <path d="M8 5v14l11-7L8 5z" />
    </svg>
  ),
  logs: (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden>
      <path d="M4 5h16M4 12h16M4 19h10" />
    </svg>
  ),
  browse: (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden>
      <circle cx="11" cy="11" r="7" />
      <path d="M20 20l-3-3" />
    </svg>
  ),
  library: (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden>
      <path d="M4 19.5A2.5 2.5 0 016.5 17H20" />
      <path d="M6.5 2H20v20H6.5A2.5 2.5 0 014 19.5v-15A2.5 2.5 0 016.5 2z" />
    </svg>
  ),
  packs: (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden>
      <path d="M21 16V8a2 2 0 00-1-1.73l-7-4a2 2 0 00-2 0l-7 4A2 2 0 003 8v8a2 2 0 001 1.73l7 4a2 2 0 002 0l7-4A2 2 0 0021 16z" />
      <path d="M3.3 7L12 12l8.7-5M12 22V12" />
    </svg>
  ),
  resources: (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden>
      <rect x="3" y="3" width="7" height="7" rx="1" />
      <rect x="14" y="3" width="7" height="7" rx="1" />
      <rect x="3" y="14" width="7" height="7" rx="1" />
      <rect x="14" y="14" width="7" height="7" rx="1" />
    </svg>
  ),
  shaders: (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden>
      <circle cx="12" cy="12" r="4" />
      <path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" />
    </svg>
  ),
  skins: (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden>
      <circle cx="12" cy="8" r="3.2" />
      <path d="M6.5 20c.8-3.2 2.9-5 5.5-5s4.7 1.8 5.5 5" />
      <path d="M16.5 4.5l1.2-1.2M18.8 7H20.5M16.5 9.5l1.2 1.2" />
    </svg>
  ),
  totems: <TotemNavIcon />,
  screenshots: (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden>
      <rect x="3" y="4" width="18" height="16" rx="2" />
      <circle cx="9" cy="10" r="2" />
      <path d="M21 16l-5-5-9 9" />
    </svg>
  ),
  settings: (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden>
      <circle cx="12" cy="12" r="3" />
      <path d="M19.4 15a1.7 1.7 0 00.3 1.8l.1.1a2 2 0 11-2.8 2.8l-.1-.1a1.7 1.7 0 00-1.8-.3 1.7 1.7 0 00-1 1.5V21a2 2 0 11-4 0v-.1a1.7 1.7 0 00-1.1-1.5 1.7 1.7 0 00-1.8.3l-.1.1a2 2 0 11-2.8-2.8l.1-.1a1.7 1.7 0 00.3-1.8 1.7 1.7 0 00-1.5-1H3a2 2 0 110-4h.1a1.7 1.7 0 001.5-1.1 1.7 1.7 0 00-.3-1.8l-.1-.1a2 2 0 112.8-2.8l.1.1a1.7 1.7 0 001.8.3H9a1.7 1.7 0 001-1.5V3a2 2 0 114 0v.1a1.7 1.7 0 001 1.5 1.7 1.7 0 001.8-.3l.1-.1a2 2 0 112.8 2.8l-.1.1a1.7 1.7 0 00-.3 1.8V9c.2.7.8 1.2 1.5 1.2H21a2 2 0 110 4h-.1a1.7 1.7 0 00-1.5 1z" />
    </svg>
  ),
  about: (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden>
      <circle cx="12" cy="12" r="9" />
      <path d="M12 10v7M12 7h.01" />
    </svg>
  ),
};

const LAUNCH_ITEMS: Array<{ id: NavId; label: string }> = [
  { id: 'play', label: 'Play' },
  { id: 'logs', label: 'Logs' },
];

const CATALOG_ITEMS: Array<{
  id: NavId;
  label: string;
  libraryKind?: LibraryActionKind;
}> = [
  { id: 'browse', label: 'Browse Mods' },
  { id: 'library', label: 'My Mods', libraryKind: 'mods' },
  { id: 'packs', label: 'Mod Packs' },
  { id: 'resources', label: 'Resource Packs', libraryKind: 'resourcepacks' },
  { id: 'shaders', label: 'Shaders' },
  { id: 'skins', label: 'Skins' },
  { id: 'totems', label: 'Totem/discs' },
  { id: 'screenshots', label: 'Screenshots' },
];

const CLIENT_ITEMS: Array<{ id: NavId; label: string }> = [
  { id: 'settings', label: 'Settings' },
  { id: 'about', label: 'About' },
];

type MenuState = {
  kind: LibraryActionKind;
  top: number;
  left: number;
};

function NavOverflowMenu({
  open,
  kind,
  top,
  left,
  onClose,
  onAction,
}: {
  open: boolean;
  kind: LibraryActionKind;
  top: number;
  left: number;
  onClose: () => void;
  onAction: (mode: LibraryActionMode) => void;
}) {
  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        onClose();
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    document.addEventListener('mousedown', onDown);
    document.addEventListener('keydown', onKey);
    return () => {
      document.removeEventListener('mousedown', onDown);
      document.removeEventListener('keydown', onKey);
    };
  }, [open, onClose]);

  if (!open) return null;

  const label = kind === 'mods' ? 'mods' : 'resource packs';

  return createPortal(
    <div
      ref={menuRef}
      className="nav-overflow-menu"
      style={{ top, left }}
      role="menu"
      aria-label={`${label} actions`}
    >
      <button
        type="button"
        className="nav-overflow-item"
        role="menuitem"
        onClick={() => {
          onAction('export');
          onClose();
        }}
      >
        Export
      </button>
      <button
        type="button"
        className="nav-overflow-item"
        role="menuitem"
        onClick={() => {
          onAction('share');
          onClose();
        }}
      >
        Share
      </button>
    </div>,
    document.body,
  );
}

export type { NavId, LibraryActionKind, LibraryActionMode };

export function Sidebar({
  active,
  onNavigate,
  account,
  accounts = [],
  accountLoading,
  onLogin,
  onLogout,
  onSwitchAccount,
  onRemoveAccount,
  onPlayAccount,
  gameRunning,
  isPlaying,
  playDisabled,
  onLibraryAction,
}: Props) {
  const others = accounts.filter(
    (a) => a.uuid.replace(/-/g, '').toLowerCase() !== account?.uuid?.replace(/-/g, '').toLowerCase(),
  );
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [peekKey, setPeekKey] = useState(0);
  const scrollRef = useRef<HTMLDivElement>(null);
  const [indicator, setIndicator] = useState<{ top: number; height: number } | null>(null);

  // One highlight pill that glides to the active page instead of jumping between rows.
  useLayoutEffect(() => {
    const wrap = scrollRef.current;
    if (!wrap) return;
    const measure = () => {
      const row = wrap.querySelector<HTMLElement>('.nav-row.active');
      if (!row) {
        setIndicator(null);
        return;
      }
      setIndicator({ top: row.offsetTop, height: row.offsetHeight });
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(wrap);
    return () => ro.disconnect();
  }, [active]);

  const renderNavButton = (
    item: { id: NavId; label: string; libraryKind?: LibraryActionKind },
  ) => {
    const hasMenu = Boolean(item.libraryKind && onLibraryAction);
    return (
      <div
        key={item.id}
        className={`nav-row${active === item.id ? ' active' : ''}${hasMenu ? ' has-overflow' : ''}`}
      >
        <button
          type="button"
          className={`nav-btn${active === item.id ? ' active' : ''}${item.id === 'play' ? ' nav-btn-play' : ''}`}
          onClick={() => onNavigate(item.id)}
          onMouseEnter={item.id === 'play' ? () => setPeekKey((k) => k + 1) : undefined}
        >
          {ICONS[item.id]}
          <span className="nav-btn-label">{item.label}</span>
          {item.id === 'play' && <PlayPeek account={account} pokeKey={peekKey} />}
        </button>
        {hasMenu && item.libraryKind && (
          <button
            type="button"
            className={`nav-overflow-btn${menu?.kind === item.libraryKind ? ' open' : ''}`}
            aria-label={`${item.label} menu`}
            aria-haspopup="menu"
            aria-expanded={menu?.kind === item.libraryKind}
            onClick={(e) => {
              e.stopPropagation();
              const rect = e.currentTarget.getBoundingClientRect();
              const width = 168;
              let left = rect.right - width;
              left = Math.max(8, Math.min(left, window.innerWidth - width - 8));
              const top = rect.bottom + 6;
              setMenu((prev) =>
                prev?.kind === item.libraryKind
                  ? null
                  : { kind: item.libraryKind!, top, left },
              );
            }}
          >
            <span aria-hidden>⋯</span>
          </button>
        )}
      </div>
    );
  };

  return (
    <aside className="sidebar">
      <div className="brand">
        <BrandLogo className="brand-mark" size={40} />
        <div className="brand-text">
          <h1>X Client</h1>
        </div>
      </div>

      <div className="sidebar-scroll" ref={scrollRef}>
        {indicator && (
          <span
            className="nav-indicator"
            aria-hidden
            style={{ transform: `translateY(${indicator.top}px)`, height: indicator.height }}
          />
        )}
        <div className="nav-group">
          <div className="nav-label">Launch</div>
          {LAUNCH_ITEMS.map((item) => renderNavButton(item))}
        </div>

        <div className="nav-group">
          <div className="nav-label">Catalog</div>
          {CATALOG_ITEMS.map((item) => renderNavButton(item))}
        </div>

        <div className="nav-group">
          <div className="nav-label">Client</div>
          {CLIENT_ITEMS.map((item) => renderNavButton(item))}
        </div>
      </div>

      {menu && onLibraryAction && (
        <NavOverflowMenu
          open
          kind={menu.kind}
          top={menu.top}
          left={menu.left}
          onClose={() => setMenu(null)}
          onAction={(mode) => onLibraryAction(menu.kind, mode)}
        />
      )}

      <div className="account-panel">
        <div className="nav-label">Account</div>
        {account ? (
          <div className="account-stack">
            <div className="account-card">
              {accountAvatarUrl(account) ? (
                <img
                  className="account-skin"
                  src={accountAvatarUrl(account)!}
                  alt=""
                  width={40}
                  height={40}
                  referrerPolicy="no-referrer"
                />
              ) : (
                <div className="account-skin placeholder" aria-hidden>
                  {account.name.charAt(0).toUpperCase()}
                </div>
              )}
              <div className="account-meta">
                <strong>{account.name}</strong>
                <span>Active · Microsoft</span>
              </div>
              <button type="button" className="btn btn-ghost account-logout" onClick={onLogout}>
                Sign out
              </button>
            </div>

            {others.length > 0 && (
              <div className="account-switch-list" role="list" aria-label="Saved accounts">
                {others.map((a) => (
                  <div className="account-switch-row" key={a.uuid} role="listitem">
                    {accountAvatarUrl(a) ? (
                      <img
                        className="account-skin sm"
                        src={accountAvatarUrl(a)!}
                        alt=""
                        width={28}
                        height={28}
                        referrerPolicy="no-referrer"
                      />
                    ) : (
                      <div className="account-skin sm placeholder" aria-hidden>
                        {a.name.charAt(0).toUpperCase()}
                      </div>
                    )}
                    <button
                      type="button"
                      className="account-switch-name"
                      onClick={() => onSwitchAccount?.(a.uuid)}
                      title={`Switch to ${a.name}`}
                    >
                      {a.name}
                    </button>
                    {onPlayAccount && (
                      <button
                        type="button"
                        className="btn btn-ghost account-play"
                        onClick={() => onPlayAccount(a.uuid)}
                        disabled={playDisabled || isPlaying?.(a.uuid)}
                        title={
                          gameRunning
                            ? `Open a second Minecraft as ${a.name}`
                            : `Play as ${a.name}`
                        }
                      >
                        {isPlaying?.(a.uuid) ? 'Playing' : gameRunning ? 'Play too' : 'Play'}
                      </button>
                    )}
                    <button
                      type="button"
                      className="btn btn-ghost account-remove"
                      onClick={() => onRemoveAccount?.(a.uuid)}
                      aria-label={`Remove ${a.name}`}
                    >
                      ×
                    </button>
                  </div>
                ))}
              </div>
            )}

            <button
              type="button"
              className="btn btn-ghost account-add"
              onClick={onLogin}
              disabled={accountLoading}
            >
              {accountLoading ? 'Opening Microsoft…' : 'Add account'}
            </button>
          </div>
        ) : (
          <button
            type="button"
            className="btn btn-primary account-login"
            onClick={onLogin}
            disabled={accountLoading}
          >
            {accountLoading ? 'Opening Microsoft…' : 'Sign in with Microsoft'}
          </button>
        )}
      </div>

      <div className="sidebar-foot">
        Sign in with Microsoft to play online. Switch accounts anytime from here.
      </div>
    </aside>
  );
}
