import { useCallback, useEffect, useRef, useState, type CSSProperties } from 'react';
import type { MsProfile, SkinProfileResult, TotemSoundInfo, TotemState } from '../types/xclient';

const VANILLA_TOTEM = `${import.meta.env.BASE_URL}totem-preview.png`;
const CLIP_SEC = 3.42;
const ZOOM_SEC = 12;

type Props = {
  account: MsProfile | null;
  skinUrl?: string | null;
  skinTitle?: string;
  onStatus?: (message: string) => void;
};

type ClipDraft = {
  filePath: string;
  title: string;
  duration: number;
  clipSeconds: number;
  start: number;
  audioUrl: string;
  peaks: number[];
};

function formatTime(sec: number) {
  const s = Math.max(0, sec);
  const m = Math.floor(s / 60);
  const r = s - m * 60;
  return `${m}:${r.toFixed(1).padStart(4, '0')}`;
}

function mimeOf(path: string) {
  const ext = path.split('.').pop()?.toLowerCase();
  if (ext === 'wav') return 'audio/wav';
  if (ext === 'ogg') return 'audio/ogg';
  if (ext === 'm4a') return 'audio/mp4';
  return 'audio/mpeg';
}

function durationOf(url: string) {
  return new Promise<number>((resolve, reject) => {
    const audio = new Audio();
    audio.preload = 'metadata';
    audio.onloadedmetadata = () => {
      const d = audio.duration;
      audio.src = '';
      if (!Number.isFinite(d) || d <= 0) reject(new Error('Could not read duration'));
      else resolve(d);
    };
    audio.onerror = () => reject(new Error('Could not load that sound'));
    audio.src = url;
  });
}

async function peaksOf(url: string, buckets = 720) {
  try {
    const res = await fetch(url);
    const buf = await res.arrayBuffer();
    const ctx = new AudioContext();
    const decoded = await ctx.decodeAudioData(buf.slice(0));
    const data = decoded.getChannelData(0);
    const out: number[] = [];
    const size = Math.max(1, Math.floor(data.length / buckets));
    for (let i = 0; i < buckets; i++) {
      let max = 0;
      const start = i * size;
      const end = Math.min(data.length, start + size);
      for (let j = start; j < end; j++) max = Math.max(max, Math.abs(data[j]));
      out.push(max);
    }
    void ctx.close();
    return out;
  } catch {
    return [];
  }
}

function clampStart(clip: ClipDraft, start: number) {
  const maxStart = Math.max(0, clip.duration - clip.clipSeconds);
  return Math.min(maxStart, Math.max(0, start));
}

function viewRange(clip: ClipDraft) {
  const span = Math.min(clip.duration, Math.max(ZOOM_SEC, clip.clipSeconds * 4));
  const ideal = clip.start + clip.clipSeconds / 2 - span / 2;
  const viewStart = Math.min(Math.max(0, ideal), Math.max(0, clip.duration - span));
  return { viewStart, viewSpan: Math.min(span, clip.duration) };
}

function peakAt(peaks: number[], duration: number, t: number) {
  if (!peaks.length || duration <= 0) return 0;
  const i = Math.min(peaks.length - 1, Math.max(0, Math.floor((t / duration) * peaks.length)));
  return peaks[i];
}

function drawWave(
  canvas: HTMLCanvasElement,
  clip: ClipDraft,
  viewStart: number,
  viewSpan: number,
  playhead: number | null,
  overview: boolean,
) {
  const ctx = canvas.getContext('2d');
  if (!ctx || viewSpan <= 0) return;
  const w = canvas.width;
  const h = canvas.height;
  ctx.clearRect(0, 0, w, h);
  ctx.fillStyle = 'rgba(255,255,255,0.08)';
  ctx.fillRect(0, 0, w, h);
  if (clip.peaks.length) {
    const bars = overview ? 320 : 240;
    const bar = w / bars;
    ctx.fillStyle = overview ? 'rgba(244,242,247,0.32)' : 'rgba(244,242,247,0.55)';
    for (let i = 0; i < bars; i++) {
      const t = viewStart + ((i + 0.5) / bars) * viewSpan;
      const mag = Math.max(overview ? 1 : 2, peakAt(clip.peaks, clip.duration, t) * (h * (overview ? 0.38 : 0.42)));
      ctx.fillRect(i * bar, h / 2 - mag, Math.max(1, bar - 0.35), mag * 2);
    }
  }
  const x0 = ((clip.start - viewStart) / viewSpan) * w;
  const x1 = ((clip.start + clip.clipSeconds - viewStart) / viewSpan) * w;
  const accent =
    getComputedStyle(document.documentElement).getPropertyValue('--accent').trim() || '#a855f7';
  ctx.save();
  ctx.globalAlpha = 0.34;
  ctx.fillStyle = accent;
  ctx.fillRect(x0, 0, Math.max(3, x1 - x0), h);
  ctx.restore();
  ctx.strokeStyle = accent;
  ctx.lineWidth = overview ? 1.5 : 2;
  ctx.strokeRect(x0 + 0.5, 0.5, Math.max(3, x1 - x0 - 1), h - 1);
  if (!overview) {
    ctx.fillStyle = 'rgba(244,242,247,0.55)';
    ctx.font = '11px sans-serif';
    ctx.fillText(formatTime(viewStart), 6, h - 6);
    ctx.textAlign = 'right';
    ctx.fillText(formatTime(viewStart + viewSpan), w - 6, h - 6);
    ctx.textAlign = 'left';
  }
  if (playhead != null && playhead >= viewStart && playhead <= viewStart + viewSpan) {
    const x = ((playhead - viewStart) / viewSpan) * w;
    ctx.strokeStyle = '#fff';
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    ctx.moveTo(x, 0);
    ctx.lineTo(x, h);
    ctx.stroke();
  }
}

export function TotemStudio({ account, skinUrl, skinTitle, onStatus }: Props) {
  const [busy, setBusy] = useState(false);
  // The skin actually equipped in the launcher; mc-heads can lag behind a fresh upload.
  const [profileSkin, setProfileSkin] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    const pick = (p: SkinProfileResult | null | undefined) => (p?.ok && (p.activeSkin?.url || p.skinUrl)) || null;
    void window.xclient
      ?.getSkinProfile?.()
      .then((p) => {
        if (!cancelled) setProfileSkin(pick(p));
      })
      .catch(() => {});
    const unsub = window.xclient?.onSkinProfileUpdated?.((p) => {
      const url = pick(p);
      if (url) setProfileSkin(url);
    });
    return () => {
      cancelled = true;
      unsub?.();
    };
  }, [account?.uuid]);
  const [totem, setTotem] = useState<{
    enabled: boolean;
    textureName: string | null;
    soundName: string | null;
    soundId: string | null;
    texturePreview: string | null;
    textureFrames: number;
    xTotem: boolean;
    soundPreview: string | null;
  }>({
    enabled: false,
    textureName: null,
    soundName: null,
    soundId: null,
    texturePreview: null,
    textureFrames: 1,
    xTotem: false,
    soundPreview: null,
  });
  const [totemSounds, setTotemSounds] = useState<TotemSoundInfo[]>([]);
  const [clip, setClip] = useState<ClipDraft | null>(null);
  const [playhead, setPlayhead] = useState<number | null>(null);
  const totemAudioRef = useRef<HTMLAudioElement | null>(null);
  const clipAudioRef = useRef<HTMLAudioElement | null>(null);
  const waveRef = useRef<HTMLCanvasElement | null>(null);
  const overviewRef = useRef<HTMLCanvasElement | null>(null);
  const clipRef = useRef<ClipDraft | null>(null);
  const clipUrlRef = useRef<string | null>(null);
  const clipTimerRef = useRef<number | null>(null);
  const playDebounceRef = useRef<number | null>(null);
  clipRef.current = clip;

  const stopClipAudio = useCallback(() => {
    const audio = clipAudioRef.current;
    if (clipTimerRef.current != null) {
      window.clearTimeout(clipTimerRef.current);
      clipTimerRef.current = null;
    }
    if (!audio) {
      setPlayhead(null);
      return;
    }
    audio.pause();
    audio.ontimeupdate = null;
    setPlayhead(null);
  }, []);

  const applyTotemResult = useCallback(
    (result: TotemState) => {
      if (result.ok && !result.needsClip && !result.cancelled) {
        setTotem({
          enabled: Boolean(result.enabled),
          textureName: result.textureName || null,
          soundName: result.soundName || null,
          soundId: result.soundId || null,
          texturePreview: result.texturePreview || null,
          textureFrames: result.textureFrames || 1,
          xTotem: Boolean(result.xTotem),
          soundPreview: result.soundPreview || null,
        });
        if (Array.isArray(result.sounds)) setTotemSounds(result.sounds);
        stopClipAudio();
        if (clipUrlRef.current) {
          URL.revokeObjectURL(clipUrlRef.current);
          clipUrlRef.current = null;
        }
        setClip(null);
      }
      if (!result.cancelled) onStatus?.(result.message || (result.ok ? 'Totem updated' : 'Totem update failed'));
    },
    [onStatus, stopClipAudio],
  );

  const playTotemPreview = useCallback((src: string | null | undefined) => {
    if (!src) return;
    try {
      totemAudioRef.current?.pause();
      const audio = new Audio(src);
      totemAudioRef.current = audio;
      const stopAt = () => {
        if (audio.currentTime >= CLIP_SEC) audio.pause();
      };
      audio.ontimeupdate = stopAt;
      window.setTimeout(() => audio.pause(), CLIP_SEC * 1000 + 80);
      void audio.play();
    } catch {
      /* ignore */
    }
  }, []);

  const playClipWindow = useCallback(
    (draft: ClipDraft) => {
      if (!draft.audioUrl) return;
      stopClipAudio();
      const audio = new Audio(draft.audioUrl);
      clipAudioRef.current = audio;
      const end = draft.start + draft.clipSeconds;
      audio.currentTime = draft.start;
      setPlayhead(draft.start);
      const halt = () => {
        audio.pause();
        audio.ontimeupdate = null;
        setPlayhead(null);
      };
      audio.ontimeupdate = () => {
        setPlayhead(audio.currentTime);
        if (audio.currentTime >= end - 0.02) halt();
      };
      audio.onended = halt;
      clipTimerRef.current = window.setTimeout(halt, draft.clipSeconds * 1000 + 80);
      void audio.play();
    },
    [stopClipAudio],
  );

  const scheduleClipPreview = useCallback(() => {
    if (playDebounceRef.current != null) window.clearTimeout(playDebounceRef.current);
    playDebounceRef.current = window.setTimeout(() => {
      if (clipRef.current) playClipWindow(clipRef.current);
    }, 90);
  }, [playClipWindow]);

  const pickTotemTexture = useCallback(async () => {
    const files = await window.xclient?.pickFiles?.({
      title: 'Import totem skin or resource pack',
      filters: [
        { name: 'Totem image or resource pack', extensions: ['png', 'zip'] },
        { name: 'PNG image', extensions: ['png'] },
        { name: 'Resource pack', extensions: ['zip'] },
      ],
    });
    const file = files?.[0];
    if (!file?.path || !window.xclient?.setTotemTexture) return;
    setBusy(true);
    try {
      applyTotemResult(await window.xclient.setTotemTexture({ filePath: file.path, title: file.name }));
    } finally {
      setBusy(false);
    }
  }, [applyTotemResult]);

  // Totems found inside the resource packs you already installed.
  const [packTotems, setPackTotems] = useState<
    Array<{ filePath: string; fileName: string; title: string; preview: string; frames: number }>
  >([]);
  const refreshPackTotems = useCallback(() => {
    void window.xclient
      ?.listPackTotems?.()
      .then((r) => setPackTotems(r?.ok ? r.packs : []))
      .catch(() => setPackTotems([]));
  }, []);
  useEffect(() => {
    refreshPackTotems();
    const onFocus = () => refreshPackTotems();
    window.addEventListener('focus', onFocus);
    return () => window.removeEventListener('focus', onFocus);
  }, [refreshPackTotems]);

  const applyPackTotem = useCallback(
    async (pack: { filePath: string; title: string }) => {
      if (!window.xclient?.setTotemTexture) return;
      setBusy(true);
      try {
        const r = await window.xclient.setTotemTexture({ filePath: pack.filePath, title: pack.title });
        applyTotemResult(r);
        if (r?.message) onStatus?.(r.message);
      } finally {
        setBusy(false);
      }
    },
    [applyTotemResult, onStatus],
  );

  const exportTotemTexture = useCallback(async () => {
    if (!window.xclient?.exportTotemTexture) return;
    setBusy(true);
    try {
      applyTotemResult(await window.xclient.exportTotemTexture());
    } finally {
      setBusy(false);
    }
  }, [applyTotemResult]);

  const pickTotemSound = useCallback(async () => {
    const files = await window.xclient?.pickFiles?.({
      title: 'Choose a totem pop sound',
      filters: [{ name: 'Sound', extensions: ['ogg', 'wav', 'mp3'] }],
    });
    const file = files?.[0];
    if (!file?.path || !window.xclient?.setTotemSound) return;
    setBusy(true);
    try {
      let audioUrl = '';
      const loaded = await window.xclient.loadTotemAudio?.({ filePath: file.path });
      if (loaded?.ok && loaded.data) {
        const bytes = Uint8Array.from(atob(loaded.data), (c) => c.charCodeAt(0));
        audioUrl = URL.createObjectURL(new Blob([bytes], { type: loaded.mime || mimeOf(file.path) }));
      }
      let duration = 0;
      if (audioUrl) {
        try {
          duration = await durationOf(audioUrl);
        } catch {
          duration = 0;
        }
      }
      if (!duration || duration > CLIP_SEC + 0.05) {
        const peaks = audioUrl ? await peaksOf(audioUrl) : [];
        if (clipUrlRef.current) URL.revokeObjectURL(clipUrlRef.current);
        clipUrlRef.current = audioUrl || null;
        const draft: ClipDraft = {
          filePath: file.path,
          title: file.name,
          duration: duration || 60,
          clipSeconds: CLIP_SEC,
          start: 0,
          audioUrl: audioUrl || '',
          peaks,
        };
        setClip(draft);
        onStatus?.(`Drag the purple window to the ${CLIP_SEC}s you want, then add it.`);
        if (audioUrl) playClipWindow(draft);
        return;
      }
      if (audioUrl) URL.revokeObjectURL(audioUrl);
      const result = await window.xclient.setTotemSound({ filePath: file.path, title: file.name, clipStart: 0 });
      applyTotemResult(result);
      if (result.ok) playTotemPreview(result.soundPreview);
    } finally {
      setBusy(false);
    }
  }, [applyTotemResult, onStatus, playClipWindow, playTotemPreview]);

  const confirmClip = useCallback(async () => {
    if (!clip || !window.xclient?.setTotemSound) return;
    setBusy(true);
    try {
      stopClipAudio();
      const result = await window.xclient.setTotemSound({
        filePath: clip.filePath,
        title: clip.title,
        clipStart: clip.start,
      });
      applyTotemResult(result);
      if (result.ok && !result.needsClip) playTotemPreview(result.soundPreview);
    } finally {
      setBusy(false);
    }
  }, [applyTotemResult, clip, playTotemPreview, stopClipAudio]);

  const nudgeClip = useCallback(
    (delta: number) => {
      setClip((prev) => {
        if (!prev) return prev;
        const next = { ...prev, start: clampStart(prev, Math.round((prev.start + delta) * 10) / 10) };
        queueMicrotask(() => playClipWindow(next));
        return next;
      });
    },
    [playClipWindow],
  );

  const applyBuiltinSound = useCallback(
    async (id: string) => {
      setBusy(true);
      try {
        const result =
          id === 'vanilla'
            ? await window.xclient?.clearTotemSound?.()
            : await window.xclient?.setTotemSound?.({ builtin: id });
        if (result) applyTotemResult(result);
        const preview =
          id === 'vanilla'
            ? null
            : result?.soundPreview || totemSounds.find((s) => s.id === id)?.preview;
        playTotemPreview(preview);
      } finally {
        setBusy(false);
      }
    },
    [applyTotemResult, playTotemPreview, totemSounds],
  );

  useEffect(() => {
    if (!window.xclient?.getTotem) return;
    void window.xclient.getTotem().then((result) => {
      if (!result?.ok) return;
      setTotem({
        enabled: Boolean(result.enabled),
        textureName: result.textureName || null,
        soundName: result.soundName || null,
        soundId: result.soundId || null,
        texturePreview: result.texturePreview || null,
          textureFrames: result.textureFrames || 1,
          xTotem: Boolean(result.xTotem),
        soundPreview: result.soundPreview || null,
      });
      if (Array.isArray(result.sounds)) setTotemSounds(result.sounds);
    });
  }, []);

  useEffect(() => {
    if (!clip) return;
    const zoom = viewRange(clip);
    if (waveRef.current) drawWave(waveRef.current, clip, zoom.viewStart, zoom.viewSpan, playhead, false);
    if (overviewRef.current) drawWave(overviewRef.current, clip, 0, clip.duration, playhead, true);
  }, [clip, playhead]);

  useEffect(
    () => () => {
      stopClipAudio();
      if (playDebounceRef.current != null) window.clearTimeout(playDebounceRef.current);
      if (clipUrlRef.current) URL.revokeObjectURL(clipUrlRef.current);
    },
    [stopClipAudio],
  );

  const resolvedSkin =
    skinUrl ||
    profileSkin ||
    (account?.uuid ? `https://mc-heads.net/skin/${account.uuid.replace(/-/g, '')}` : null);

  const maxStart = clip ? Math.max(0, clip.duration - clip.clipSeconds) : 0;
  const zoom = clip ? viewRange(clip) : { viewStart: 0, viewSpan: 1 };

  const timeFromCanvas = (canvas: HTMLCanvasElement, clientX: number, viewStart: number, viewSpan: number) => {
    const rect = canvas.getBoundingClientRect();
    const t = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    return viewStart + t * viewSpan;
  };

  return (
    <section className="skins-totem-studio">
      <div className="skins-totem-hero">
        <div className="skins-totem-preview" aria-hidden>
          {totem.texturePreview && totem.textureFrames > 1 ? (
            <div
              className="totem-anim-preview"
              style={
                {
                  backgroundImage: `url(${totem.texturePreview})`,
                  '--frames': totem.textureFrames,
                } as CSSProperties
              }
            />
          ) : (
            <img src={totem.texturePreview || VANILLA_TOTEM} alt="" />
          )}
        </div>
        <div className="skins-totem-copy">
          <strong>{totem.textureName || 'Vanilla totem'}</strong>
          <span>
            {totem.soundName ? `Pop · ${totem.soundName}` : 'Vanilla pop sound'}
            {totem.enabled ? ' · Pack enabled' : ''}
          </span>
        </div>
      </div>

      <div className="skins-totem-section">
        <div className="skins-recent-label">Texture</div>
        <div className="skins-totem-actions">
          <button
            type="button"
            className={`btn ${totem.xTotem ? 'btn-ghost' : 'btn-primary'} totem-x-btn`}
            disabled={busy || totem.xTotem || !window.xclient?.setXClientTotem}
            title="An X in your accent colour with a glowing outline"
            onClick={() => {
              setBusy(true);
              void window.xclient
                ?.setXClientTotem?.()
                .then((r) => {
                  if (!r) return;
                  applyTotemResult(r);
                  if (r.message) onStatus?.(r.message);
                })
                .finally(() => setBusy(false));
            }}
          >
            {totem.xTotem ? 'X Client totem on' : 'X Client totem'}
          </button>
          <button type="button" className="btn btn-ghost" disabled={busy} onClick={() => void pickTotemTexture()}>
            Import
          </button>
          <button
            type="button"
            className="btn btn-ghost"
            disabled={busy || !totem.texturePreview || !window.xclient?.exportTotemTexture}
            onClick={() => void exportTotemTexture()}
          >
            Export
          </button>
          <button
            type="button"
            className="btn btn-ghost"
            disabled={busy || !resolvedSkin || !window.xclient?.setTotemFromSkin}
            onClick={() => {
              if (!resolvedSkin) return;
              setBusy(true);
              void window.xclient
                ?.setTotemFromSkin?.({
                  url: resolvedSkin,
                  title: skinTitle || `${account?.name || 'account'} skin`,
                })
                .then((r) => r && applyTotemResult(r))
                .finally(() => setBusy(false));
            }}
          >
            Use my skin
          </button>
          {totem.texturePreview && (
            <button
              type="button"
              className="btn btn-danger"
              disabled={busy}
              onClick={() => {
                setBusy(true);
                void window.xclient
                  ?.clearTotem?.()
                  .then((r) => r && applyTotemResult(r))
                  .finally(() => setBusy(false));
              }}
            >
              Remove
            </button>
          )}
        </div>
      </div>

      {packTotems.length > 0 && (
        <div className="skins-totem-section">
          <div className="skins-recent-label">From your resource packs</div>
          <div className="pack-totem-grid">
            {packTotems.map((p) => {
              const active = totem.textureName === p.title;
              return (
                <button
                  key={p.filePath}
                  type="button"
                  className={`pack-totem-chip${active ? ' active' : ''}`}
                  disabled={busy}
                  title={`Use the totem from ${p.fileName}`}
                  onClick={() => void applyPackTotem(p)}
                >
                  {p.frames > 1 ? (
                    <span
                      className="totem-anim-preview"
                      style={{ backgroundImage: `url(${p.preview})`, '--frames': p.frames } as CSSProperties}
                    />
                  ) : (
                    <img src={p.preview} alt="" />
                  )}
                  <span className="pack-totem-name">{p.title}</span>
                </button>
              );
            })}
          </div>
        </div>
      )}

      <div className="skins-totem-section">
        <div className="skins-recent-label">Pop sound</div>
        <div className="skins-sound-grid">
          <button
            type="button"
            className={`skins-sound-chip${!totem.soundId ? ' active' : ''}`}
            disabled={busy}
            onClick={() => void applyBuiltinSound('vanilla')}
          >
            <span className="skins-sound-wave" aria-hidden />
            <span>Vanilla</span>
          </button>
          {totemSounds.map((sound) => (
            <button
              key={sound.id}
              type="button"
              className={`skins-sound-chip${totem.soundId === sound.id ? ' active' : ''}`}
              disabled={busy}
              onClick={() => void applyBuiltinSound(sound.id)}
            >
              <img className="skins-sound-totem" src={VANILLA_TOTEM} alt="" />
              <span>{sound.name}</span>
            </button>
          ))}
          <button
            type="button"
            className="skins-sound-chip skins-sound-chip-add"
            disabled={busy}
            onClick={() => void pickTotemSound()}
            title="Add a custom pop sound"
          >
            <img className="skins-sound-totem" src={VANILLA_TOTEM} alt="" />
            <span>Add sound…</span>
          </button>
        </div>
        {totem.soundId && (
          <div className="skins-totem-actions">
            <button
              type="button"
              className="btn btn-danger"
              disabled={busy}
              onClick={() => {
                setBusy(true);
                void window.xclient
                  ?.clearTotemSound?.({ forget: true })
                  .then((r) => r && applyTotemResult(r))
                  .finally(() => setBusy(false));
              }}
            >
              Remove
            </button>
          </div>
        )}
        {clip && (
          <div
            className="skins-sound-clipper"
            tabIndex={0}
            onKeyDown={(e) => {
              if (e.key === 'ArrowLeft') {
                e.preventDefault();
                nudgeClip(e.shiftKey ? -1 : -0.1);
              } else if (e.key === 'ArrowRight') {
                e.preventDefault();
                nudgeClip(e.shiftKey ? 1 : 0.1);
              } else if (e.key === ' ') {
                e.preventDefault();
                playClipWindow(clip);
              }
            }}
          >
            <div className="skins-recent-label">Clip {CLIP_SEC}s from {clip.title}</div>
            <p>
              {formatTime(clip.start)} to {formatTime(clip.start + clip.clipSeconds)} of {formatTime(clip.duration)} ·
              only this {CLIP_SEC}s plays in-game. Drag the purple window or click the waveform to hear that spot.
            </p>
            <canvas
              ref={waveRef}
              className="skins-sound-wave-canvas"
              width={720}
              height={120}
              onMouseDown={(e) => {
                const canvas = waveRef.current;
                if (!canvas || !clipRef.current) return;
                const draft = clipRef.current;
                const zoomNow = viewRange(draft);
                const at = timeFromCanvas(canvas, e.clientX, zoomNow.viewStart, zoomNow.viewSpan);
                const grab = at >= draft.start && at <= draft.start + draft.clipSeconds;
                const originStart = draft.start;
                const originAt = at;
                if (!grab) {
                  setClip({ ...draft, start: clampStart(draft, at) });
                  scheduleClipPreview();
                }
                const move = (ev: MouseEvent) => {
                  const cur = clipRef.current;
                  if (!cur) return;
                  const z = viewRange(cur);
                  const t = timeFromCanvas(canvas, ev.clientX, z.viewStart, z.viewSpan);
                  const start = grab ? originStart + (t - originAt) : t;
                  setClip({ ...cur, start: clampStart(cur, start) });
                  scheduleClipPreview();
                };
                const up = () => {
                  window.removeEventListener('mousemove', move);
                  window.removeEventListener('mouseup', up);
                  if (clipRef.current) playClipWindow(clipRef.current);
                };
                window.addEventListener('mousemove', move);
                window.addEventListener('mouseup', up);
              }}
            />
            <div className="skins-sound-wave-meta">
              <span>Zoomed ~{zoom.viewSpan.toFixed(0)}s around the clip</span>
              <span>Click a beat, then fine-tune with ±0.1s</span>
            </div>
            <canvas
              ref={overviewRef}
              className="skins-sound-wave-overview"
              width={720}
              height={32}
              title="Whole file. Click to jump"
              onMouseDown={(e) => {
                const canvas = overviewRef.current;
                const draft = clipRef.current;
                if (!canvas || !draft) return;
                const jump = (clientX: number) => {
                  const cur = clipRef.current;
                  if (!cur) return;
                  const t = timeFromCanvas(canvas, clientX, 0, cur.duration);
                  setClip({ ...cur, start: clampStart(cur, t) });
                  scheduleClipPreview();
                };
                jump(e.clientX);
                const move = (ev: MouseEvent) => jump(ev.clientX);
                const up = () => {
                  window.removeEventListener('mousemove', move);
                  window.removeEventListener('mouseup', up);
                  if (clipRef.current) playClipWindow(clipRef.current);
                };
                window.addEventListener('mousemove', move);
                window.addEventListener('mouseup', up);
              }}
            />
            <input
              type="range"
              min={0}
              max={maxStart}
              step={0.05}
              value={clip.start}
              disabled={busy || maxStart <= 0}
              onChange={(e) => {
                const start = Number(e.target.value);
                setClip((prev) => (prev ? { ...prev, start } : prev));
                scheduleClipPreview();
              }}
              onMouseUp={() => clipRef.current && playClipWindow(clipRef.current)}
              onTouchEnd={() => clipRef.current && playClipWindow(clipRef.current)}
            />
            <div className="skins-totem-actions">
              <button type="button" className="btn btn-ghost" disabled={busy} onClick={() => nudgeClip(-1)}>
                −1s
              </button>
              <button type="button" className="btn btn-ghost" disabled={busy} onClick={() => nudgeClip(-0.1)}>
                −0.1s
              </button>
              <button type="button" className="btn btn-ghost" disabled={busy} onClick={() => playClipWindow(clip)}>
                Play {CLIP_SEC}s
              </button>
              <button type="button" className="btn btn-ghost" disabled={busy} onClick={() => nudgeClip(0.1)}>
                +0.1s
              </button>
              <button type="button" className="btn btn-ghost" disabled={busy} onClick={() => nudgeClip(1)}>
                +1s
              </button>
              <button type="button" className="btn btn-primary" disabled={busy} onClick={() => void confirmClip()}>
                Add {CLIP_SEC}s clip
              </button>
              <button
                type="button"
                className="btn btn-ghost"
                disabled={busy}
                onClick={() => {
                  stopClipAudio();
                  if (clipUrlRef.current) {
                    URL.revokeObjectURL(clipUrlRef.current);
                    clipUrlRef.current = null;
                  }
                  setClip(null);
                }}
              >
                Cancel
              </button>
            </div>
          </div>
        )}
      </div>
    </section>
  );
}
