import { useEffect, useState } from 'react';
import type { PlaytimeInfo } from '../types/xclient';

const EMPTY: PlaytimeInfo = {
  profileId: 'default',
  totalMs: 0,
  storedMs: 0,
  sessionMs: 0,
  sessions: 0,
  lastPlayedAt: null,
  running: false,
};

export function formatPlaytime(ms: number): string {
  const totalSec = Math.max(0, Math.floor(ms / 1000));
  const hours = Math.floor(totalSec / 3600);
  const minutes = Math.floor((totalSec % 3600) / 60);
  const seconds = totalSec % 60;
  if (hours > 0) {
    return minutes > 0 ? `${hours}h ${minutes}m` : `${hours}h`;
  }
  if (minutes > 0) {
    return seconds > 0 && minutes < 10 ? `${minutes}m ${seconds}s` : `${minutes}m`;
  }
  return `${seconds}s`;
}

export function usePlaytime(profileId: string, gameRunning: boolean) {
  const [playtime, setPlaytime] = useState<PlaytimeInfo>(EMPTY);

  useEffect(() => {
    let cancelled = false;

    const refresh = async () => {
      if (!window.xclient?.getPlaytime) {
        if (!cancelled) setPlaytime({ ...EMPTY, profileId, running: gameRunning });
        return;
      }
      try {
        const info = await window.xclient.getPlaytime(profileId);
        if (!cancelled) setPlaytime(info);
      } catch {
        /* keep last */
      }
    };

    void refresh();
    // Totals only move while the game runs; when idle one read is enough
    // (the effect below re-reads as soon as the game stops).
    const interval = gameRunning ? window.setInterval(() => void refresh(), 1000) : 0;

    return () => {
      cancelled = true;
      if (interval) window.clearInterval(interval);
    };
  }, [profileId, gameRunning]);

  // Refresh as soon as the game stops so saved totals appear immediately
  useEffect(() => {
    if (gameRunning || !window.xclient?.getPlaytime) return;
    let cancelled = false;
    const t = window.setTimeout(() => {
      void window.xclient?.getPlaytime?.(profileId).then((info) => {
        if (!cancelled && info) setPlaytime(info);
      });
    }, 400);
    return () => {
      cancelled = true;
      window.clearTimeout(t);
    };
  }, [gameRunning, profileId]);

  return playtime;
}
