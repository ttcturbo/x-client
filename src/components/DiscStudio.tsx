import { useCallback, useEffect, useRef, useState, type CSSProperties } from 'react';
import type { DiscInfo, DiscState } from '../types/xclient';

type Props = {
  onStatus?: (message: string) => void;
};

export function DiscStudio({ onStatus }: Props) {
  const [discs, setDiscs] = useState<DiscInfo[]>([]);
  const [selectedId, setSelectedId] = useState('cat');
  const [youtubeUrl, setYoutubeUrl] = useState('');
  const [busy, setBusy] = useState(false);
  const [busyLabel, setBusyLabel] = useState('Working…');
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const previewUrlRef = useRef<string | null>(null);

  const volumeTimer = useRef<number | null>(null);

  const selected = discs.find((d) => d.id === selectedId) || discs[0] || null;
  const selectedVolume = selected?.volume ?? 100;

  const stopPreview = useCallback(() => {
    const audio = audioRef.current;
    if (audio) {
      audio.pause();
      audio.src = '';
      audioRef.current = null;
    }
    if (previewUrlRef.current) {
      URL.revokeObjectURL(previewUrlRef.current);
      previewUrlRef.current = null;
    }
    if (volumeTimer.current != null) {
      window.clearTimeout(volumeTimer.current);
      volumeTimer.current = null;
    }
  }, []);

  const applyResult = useCallback(
    (result: DiscState | undefined) => {
      if (!result) return;
      if (Array.isArray(result.discs)) setDiscs(result.discs);
      if (result.message) onStatus?.(result.message);
    },
    [onStatus],
  );

  useEffect(() => {
    if (!window.xclient?.getDiscs) return;
    void window.xclient.getDiscs().then((result) => {
      if (Array.isArray(result.discs) && result.discs.length) {
        setDiscs(result.discs);
        setSelectedId((cur) => (result.discs!.some((d) => d.id === cur) ? cur : result.discs![0].id));
      }
      if (result.message && !result.ok) onStatus?.(result.message);
    });
    return () => stopPreview();
  }, [onStatus, stopPreview]);

  const pickMp3 = useCallback(async () => {
    if (!selected || !window.xclient?.setDiscFromFile) return;
    const files = await window.xclient.pickFiles?.({
      title: `Replace ${selected.name}`,
      filters: [{ name: 'Audio', extensions: ['mp3', 'ogg', 'wav', 'm4a', 'flac'] }],
    });
    const file = files?.[0];
    if (!file?.path) return;
    setBusy(true);
    setBusyLabel('Converting…');
    onStatus?.('Converting audio…');
    try {
      applyResult(
        await window.xclient.setDiscFromFile({
          discId: selected.id,
          filePath: file.path,
          title: file.name,
          playback: selected.playback === 'ears' ? 'ears' : 'jukebox',
        }),
      );
    } finally {
      setBusy(false);
    }
  }, [applyResult, onStatus, selected]);

  const applyYoutube = useCallback(async () => {
    if (!selected || !window.xclient?.setDiscFromYoutube) return;
    const url = youtubeUrl.trim();
    if (!url) {
      onStatus?.('Paste a YouTube URL.');
      return;
    }
    setBusy(true);
    setBusyLabel('Working…');
    onStatus?.('Downloading from YouTube…');
    try {
      applyResult(
        await window.xclient.setDiscFromYoutube({
          discId: selected.id,
          url,
          playback: selected.playback === 'ears' ? 'ears' : 'jukebox',
        }),
      );
    } finally {
      setBusy(false);
    }
  }, [applyResult, onStatus, selected, youtubeUrl]);

  const setPlayback = useCallback(
    async (playback: 'jukebox' | 'ears') => {
      if (!selected || !window.xclient?.setDiscPlayback) return;
      if ((selected.playback || 'jukebox') === playback) return;
      setBusy(true);
      setBusyLabel('Updating…');
      try {
        applyResult(await window.xclient.setDiscPlayback({ discId: selected.id, playback }));
      } finally {
        setBusy(false);
      }
    },
    [applyResult, selected],
  );

  const commitVolume = useCallback(
    (volume: number) => {
      if (!selected || !window.xclient?.setDiscVolume) return;
      if (volumeTimer.current != null) window.clearTimeout(volumeTimer.current);
      volumeTimer.current = window.setTimeout(() => {
        volumeTimer.current = null;
        void window.xclient?.setDiscVolume?.({ discId: selected.id, volume }).then((result) => {
          if (result?.ok && Array.isArray(result.discs)) setDiscs(result.discs);
        });
      }, 120);
    },
    [selected],
  );

  const changeVolume = useCallback(
    (volume: number) => {
      if (!selected) return;
      const next = Math.min(200, Math.max(0, Math.round(volume)));
      setDiscs((cur) => cur.map((d) => (d.id === selected.id ? { ...d, volume: next } : d)));
      if (audioRef.current) audioRef.current.volume = Math.min(1, Math.max(0, next / 100));
      commitVolume(next);
    },
    [commitVolume, selected],
  );

  const previewSelected = useCallback(async () => {
    if ((!selected?.custom && selected?.playback !== 'ears') || !window.xclient?.previewDisc) return;
    stopPreview();
    const result = await window.xclient.previewDisc({ discId: selected.id });
    if (!result.ok || !result.preview) {
      onStatus?.(result.message || 'Could not preview that disc.');
      return;
    }
    const audio = new Audio(result.preview);
    audio.volume = Math.min(1, Math.max(0, (selected.volume ?? 100) / 100));
    audioRef.current = audio;
    void audio.play().catch(() => onStatus?.('Could not play that preview.'));
  }, [onStatus, selected, stopPreview]);

  const restoreSelected = useCallback(async () => {
    if (!selected?.custom || !window.xclient?.clearDisc) return;
    stopPreview();
    setBusy(true);
    setBusyLabel('Restoring…');
    try {
      applyResult(await window.xclient.clearDisc({ discId: selected.id }));
    } finally {
      setBusy(false);
    }
  }, [applyResult, selected, stopPreview]);

  const restoreAll = useCallback(async () => {
    if (!window.xclient?.clearAllDiscs) return;
    stopPreview();
    setBusy(true);
    setBusyLabel('Restoring…');
    try {
      applyResult(await window.xclient.clearAllDiscs());
    } finally {
      setBusy(false);
    }
  }, [applyResult, stopPreview]);

  return (
    <div className="disc-studio">
      <div className="disc-grid" role="list">
        {discs.map((disc) => {
          const active = selected?.id === disc.id;
          return (
            <button
              key={disc.id}
              type="button"
              role="listitem"
              className={`disc-card${active ? ' active' : ''}${disc.custom ? ' custom' : ''}`}
              aria-pressed={active}
              disabled={busy}
              onClick={() => {
                stopPreview();
                setSelectedId(disc.id);
              }}
            >
              {disc.icon ? (
                <img className="disc-card-icon" src={disc.icon} alt="" />
              ) : (
                <span className="disc-vinyl" style={{ '--disc-color': disc.color } as CSSProperties} />
              )}
              <strong>{disc.name}</strong>
              <span>{disc.custom ? disc.sourceName || 'Custom' : disc.artist}</span>
              {disc.playback === 'ears' ? <em>In ears</em> : null}
            </button>
          );
        })}
      </div>

      {selected && (
        <div className="disc-editor">
          <div className="skins-totem-hero">
            <div className="skins-totem-preview disc-editor-preview" aria-hidden>
              {selected.icon ? (
                <img src={selected.icon} alt="" />
              ) : (
                <span className="disc-vinyl disc-vinyl-lg" style={{ '--disc-color': selected.color } as CSSProperties} />
              )}
            </div>
            <div className="skins-totem-copy">
              <strong>{selected.name}</strong>
              <span>
                {selected.custom
                  ? `Custom · ${selected.sourceName || (selected.source === 'youtube' ? 'YouTube' : 'MP3')}`
                  : `Vanilla · ${selected.artist}`}
                {` · ${selected.playback === 'ears' ? 'In ears' : 'Jukebox'}`}
              </span>
            </div>
          </div>

          <div className="skins-totem-section">
            <div className="skins-url-label" id="disc-playback-label">
              Play from
            </div>
            <div className="skins-import-toggle disc-playback-toggle" role="group" aria-labelledby="disc-playback-label">
              <button
                type="button"
                className={selected.playback !== 'ears' ? 'active' : ''}
                aria-pressed={selected.playback !== 'ears'}
                disabled={busy}
                onClick={() => void setPlayback('jukebox')}
              >
                Jukebox
              </button>
              <button
                type="button"
                className={selected.playback === 'ears' ? 'active' : ''}
                aria-pressed={selected.playback === 'ears'}
                disabled={busy}
                onClick={() => void setPlayback('ears')}
              >
                In ears
              </button>
            </div>
          </div>

          <div className="skins-totem-section">
            <label className="skins-url-label" htmlFor="disc-volume">
              Volume · {selectedVolume}%
            </label>
            <input
              id="disc-volume"
              className="disc-volume-slider"
              type="range"
              min={0}
              max={200}
              step={1}
              value={selectedVolume}
              disabled={busy}
              aria-valuemin={0}
              aria-valuemax={200}
              aria-valuenow={selectedVolume}
              onChange={(e) => changeVolume(Number(e.target.value))}
            />
          </div>

          <div className="skins-totem-section">
            <label className="skins-url-label" htmlFor="disc-youtube-url">
              YouTube URL
            </label>
            <div className="skins-url-row">
              <input
                id="disc-youtube-url"
                className="settings-code-box settings-code-box-single"
                value={youtubeUrl}
                placeholder="https://www.youtube.com/watch?v=…"
                autoComplete="off"
                spellCheck={false}
                disabled={busy}
                onChange={(e) => setYoutubeUrl(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') void applyYoutube();
                }}
              />
              <button type="button" className="btn btn-primary" disabled={busy} onClick={() => void applyYoutube()}>
                {busy ? busyLabel : 'Replace'}
              </button>
            </div>
          </div>

          <div className="skins-totem-actions">
            <button type="button" className="btn btn-ghost" disabled={busy} onClick={() => void pickMp3()}>
              Import MP3
            </button>
            <button
              type="button"
              className="btn btn-ghost"
              disabled={busy || (!selected.custom && selected.playback !== 'ears')}
              onClick={() => void previewSelected()}
            >
              Preview
            </button>
            <button
              type="button"
              className="btn btn-ghost"
              disabled={busy || !selected.custom}
              onClick={() => void restoreSelected()}
            >
              Restore vanilla
            </button>
            <button
              type="button"
              className="btn btn-danger"
              disabled={busy || !discs.some((d) => d.custom)}
              onClick={() => void restoreAll()}
            >
              Restore all
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
