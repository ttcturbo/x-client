import { useEffect, useState } from 'react';
import { LiveHudStrip } from './LiveHudStrip';
import { RecordingPanel } from './RecordingPanel';

type Props = {
  title?: string;
};

export function TitleBar(_props: Props = {}) {
  const [maximized, setMaximized] = useState(false);
  const desktop = Boolean(window.xclient?.isDesktop && window.xclient.windowMinimize);

  useEffect(() => {
    if (!window.xclient?.windowIsMaximized) return;
    void window.xclient.windowIsMaximized().then(setMaximized);
    return window.xclient.onWindowState?.((state) => {
      setMaximized(Boolean(state.maximized));
    });
  }, []);

  if (!desktop) return null;

  return (
    <header className="titlebar" aria-label="Window">
      <div className="titlebar-drag" />
      {window.xclient?.listRecordingSources ? <RecordingPanel titlebar /> : null}
      <LiveHudStrip />
      <div className="titlebar-controls">
        <button
          type="button"
          className="titlebar-btn"
          aria-label="Minimize"
          onClick={() => void window.xclient?.windowMinimize?.()}
        >
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden>
            <path d="M1 5h8" stroke="currentColor" strokeWidth="1.2" />
          </svg>
        </button>
        <button
          type="button"
          className="titlebar-btn"
          aria-label={maximized ? 'Restore' : 'Maximize'}
          onClick={() => void window.xclient?.windowMaximizeToggle?.()}
        >
          {maximized ? (
            <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden>
              <path
                d="M3 2h5v5H3V2zm-1 1v5h5"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.1"
              />
            </svg>
          ) : (
            <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden>
              <rect
                x="1.5"
                y="1.5"
                width="7"
                height="7"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.2"
              />
            </svg>
          )}
        </button>
        <button
          type="button"
          className="titlebar-btn titlebar-btn-close"
          aria-label="Close"
          onClick={() => void window.xclient?.windowClose?.()}
        >
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden>
            <path d="M2 2l6 6M8 2L2 8" stroke="currentColor" strokeWidth="1.2" />
          </svg>
        </button>
      </div>
    </header>
  );
}
