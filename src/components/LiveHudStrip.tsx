import { useEffect, useState } from 'react';
import { formatClock, loadAppearance } from '../appearance';
import type { LiveHudState } from '../types/xclient';

const EMPTY: LiveHudState = {
  fps: false,
  armor: false,
  clock: false,
  session: false,
  coords: false,
  sessionStart: Date.now(),
  gameRunning: false,
};

function formatSession(ms: number) {
  const s = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  if (h > 0) return `${h}h ${m}m`;
  if (m > 0) return `${m}m ${sec}s`;
  return `${sec}s`;
}

/** In-launcher live chips: clock + session (game overlay also shows them when enabled). */
export function LiveHudStrip() {
  const [flags, setFlags] = useState<LiveHudState>(EMPTY);
  const [clock, setClock] = useState(() => formatClock());
  const [sessionLabel, setSessionLabel] = useState('0s');

  useEffect(() => {
    if (!window.xclient?.onLiveHudState) return;
    const unsub = window.xclient.onLiveHudState((next) => {
      setFlags((prev) => ({ ...prev, ...next }));
    });
    const pull = () => {
      void window.xclient?.requestLiveHudState?.().catch(() => {
        /* ignore until mod menu ready */
      });
    };
    pull();
    const t = window.setTimeout(pull, 400);
    return () => {
      window.clearTimeout(t);
      unsub?.();
    };
  }, []);

  useEffect(() => {
    const needsTick = flags.clock || (flags.session && flags.gameRunning);
    if (!needsTick) return;
    const tick = () => {
      if (flags.clock) setClock(formatClock(new Date(), loadAppearance().militaryTime));
      if (flags.session && flags.gameRunning) {
        setSessionLabel(formatSession(Date.now() - (flags.sessionStart || Date.now())));
      }
    };
    tick();
    const id = window.setInterval(tick, 1000);
    return () => window.clearInterval(id);
  }, [flags.clock, flags.session, flags.gameRunning, flags.sessionStart]);

  const chips: Array<{ key: string; label: string }> = [];
  if (flags.clock) chips.push({ key: 'clock', label: clock });
  if (flags.session && flags.gameRunning) {
    chips.push({ key: 'session', label: `Session ${sessionLabel}` });
  }

  if (!chips.length) return null;

  return (
    <div className="live-hud-strip" aria-label="Live status">
      {chips.map((chip) => (
        <span key={chip.key} className="live-hud-chip">
          {chip.label}
        </span>
      ))}
    </div>
  );
}
