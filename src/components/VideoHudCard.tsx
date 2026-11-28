import { useState } from 'react';

type Props = {
  onStatus?: (message: string) => void;
};

const URL_KEY = 'xclient.videoHud.lastUrl';

/** Paste a link and it plays in a small player over the game, top right. */
export function VideoHudCard({ onStatus }: Props) {
  const [url, setUrl] = useState(() => {
    try {
      return localStorage.getItem(URL_KEY) || '';
    } catch {
      return '';
    }
  });
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState('');
  const available = Boolean(window.xclient?.playVideoHud);

  const play = async () => {
    const clean = url.trim();
    if (!clean || !window.xclient?.playVideoHud) return;
    setBusy(true);
    try {
      const r = await window.xclient.playVideoHud(clean);
      setNote(r.message);
      onStatus?.(r.message);
      if (r.ok) {
        try {
          localStorage.setItem(URL_KEY, clean);
        } catch {
          /* ignore */
        }
      }
    } finally {
      setBusy(false);
    }
  };

  const stop = async () => {
    const r = await window.xclient?.stopVideoHud?.();
    if (r) {
      setNote(r.message);
      onStatus?.(r.message);
    }
  };

  return (
    <div className="video-hud-card">
      <p className="settings-hint">
        Plays in a small window at the top right of your screen, on top of Minecraft. It clicks straight through, so
        it never gets in the way of gameplay. Open chat and hover it to pause, skip ±5 seconds, scrub, drag it
        anywhere, or resize it from the bottom corners. No relog needed.
      </p>
      <form
        className="skins-url-row skins-url-row-3"
        onSubmit={(e) => {
          e.preventDefault();
          void play();
        }}
      >
        <input
          className="settings-code-box"
          style={{ marginTop: 0, resize: 'none' }}
          value={url}
          placeholder="YouTube link or direct video URL"
          spellCheck={false}
          autoComplete="off"
          onChange={(e) => setUrl(e.target.value)}
        />
        <button type="submit" className="btn btn-primary" disabled={!available || busy || !url.trim()}>
          {busy ? '…' : 'Play'}
        </button>
        <button type="button" className="btn btn-ghost" disabled={!available} onClick={() => void stop()}>
          Stop
        </button>
      </form>
      {note && <p className="settings-hint video-hud-note">{note}</p>}
    </div>
  );
}
