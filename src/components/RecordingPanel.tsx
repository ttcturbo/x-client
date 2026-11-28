import { useEffect, useRef, useState } from 'react';

type CaptureSource = {
  id: string;
  name: string;
  displayId?: string;
  thumbnailDataUrl?: string | null;
};

type MediaDeviceOpt = { deviceId: string; label: string };

type Props = {
  /** Compact Start/Stop for title bar / hub */
  compact?: boolean;
  /** Title-bar chip style (even denser than compact) */
  titlebar?: boolean;
  /** Device options only: no Start/Stop (Settings) */
  devicesOnly?: boolean;
  onStatus?: (msg: string) => void;
};

const PREFS_KEY = 'xclient.recording.prefs';

function loadPrefs() {
  try {
    const raw = localStorage.getItem(PREFS_KEY);
    if (!raw) return null;
    return JSON.parse(raw) as {
      sourceId?: string;
      micId?: string;
      includeMic?: boolean;
    };
  } catch {
    return null;
  }
}

function savePrefs(prefs: Record<string, unknown>) {
  try {
    localStorage.setItem(PREFS_KEY, JSON.stringify(prefs));
  } catch {
    /* ignore */
  }
}

function preferMinecraft(sources: CaptureSource[]) {
  return (
    sources.find((s) => /minecraft/i.test(s.name)) ||
    sources.find((s) => /x client/i.test(s.name)) ||
    sources[0] ||
    null
  );
}

export function RecordingPanel({ compact, titlebar, devicesOnly, onStatus }: Props) {
  const saved = loadPrefs();
  const [sources, setSources] = useState<CaptureSource[]>([]);
  const [sourceId, setSourceId] = useState(saved?.sourceId || '');
  const [mics, setMics] = useState<MediaDeviceOpt[]>([]);
  const [micId, setMicId] = useState(saved?.micId || '');
  const [includeMic, setIncludeMic] = useState(saved?.includeMic ?? true);
  const [recording, setRecording] = useState(false);
  const [busy, setBusy] = useState(false);
  const recordingRef = useRef(false);
  const startRef = useRef<() => Promise<void>>(async () => undefined);
  const stopRef = useRef<() => void>(() => undefined);
  const [recDir, setRecDir] = useState('');
  const [elapsed, setElapsed] = useState(0);

  const gameVideoRef = useRef<HTMLVideoElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const recorderRef = useRef<MediaRecorder | null>(null);
  const chunksRef = useRef<Blob[]>([]);
  const streamsRef = useRef<{ game?: MediaStream; mic?: MediaStream; mixed?: MediaStream }>({});
  const rafRef = useRef(0);
  const startedAtRef = useRef(0);

  const refreshDevices = async () => {
    try {
      // Prompt once (microphone only) so labels populate.
      if (navigator.mediaDevices?.getUserMedia) {
        try {
          const tmp = await navigator.mediaDevices.getUserMedia({ audio: true, video: false });
          tmp.getTracks().forEach((t) => t.stop());
        } catch {
          /* user may deny; still list what we can */
        }
      }
      const devices = await navigator.mediaDevices.enumerateDevices();
      const micList = devices
        .filter((d) => d.kind === 'audioinput')
        .map((d, i) => ({ deviceId: d.deviceId, label: d.label || `Microphone ${i + 1}` }));
      setMics(micList);
      if (!micId && micList[0]) setMicId(micList[0].deviceId);
    } catch (err) {
      onStatus?.(err instanceof Error ? err.message : 'Could not list media devices');
    }
  };

  const refreshSources = async () => {
    if (!window.xclient?.listRecordingSources) return;
    const res = await window.xclient.listRecordingSources();
    const list = res.sources || [];
    setSources(list);
    const preferred = preferMinecraft(list);
    if (preferred && (!sourceId || !list.some((s) => s.id === sourceId))) {
      setSourceId(preferred.id);
    }
  };

  useEffect(() => {
    void refreshDevices();
    void refreshSources();
    void window.xclient?.getRecordingsDir?.().then((r) => {
      if (r?.path) setRecDir(r.path);
    });
    const onDev = () => void refreshDevices();
    navigator.mediaDevices?.addEventListener?.('devicechange', onDev);
    return () => {
      navigator.mediaDevices?.removeEventListener?.('devicechange', onDev);
      if (!devicesOnly) stopAll(false);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    savePrefs({ sourceId, micId, includeMic });
  }, [sourceId, micId, includeMic]);

  useEffect(() => {
    recordingRef.current = recording;
    if (!devicesOnly) {
      void window.xclient?.setRecordingState?.({ recording, source: 'launcher' });
    }
  }, [recording, devicesOnly]);

  useEffect(() => {
    if (devicesOnly || !window.xclient?.onRecordingCommand) return;
    return window.xclient.onRecordingCommand((payload) => {
      const ts = Number(payload?.ts) || 0;
      if (ts > 0 && Date.now() - ts > 8000) return;
      const action = String(payload?.action || '').toLowerCase();
      if (action === 'toggle') {
        if (recordingRef.current) stopRef.current();
        else void startRef.current();
        return;
      }
      if (action === 'start' && !recordingRef.current) void startRef.current();
      if (action === 'stop' && recordingRef.current) stopRef.current();
    });
  }, [devicesOnly]);

  useEffect(() => {
    if (!recording) return;
    const t = window.setInterval(() => {
      setElapsed(Math.floor((Date.now() - startedAtRef.current) / 1000));
    }, 500);
    return () => clearInterval(t);
  }, [recording]);

  const stopTracks = (stream?: MediaStream) => {
    stream?.getTracks().forEach((t) => {
      try {
        t.stop();
      } catch {
        /* ignore */
      }
    });
  };

  const stopAll = (save: boolean) => {
    cancelAnimationFrame(rafRef.current);
    const rec = recorderRef.current;
    if (rec && rec.state !== 'inactive') {
      try {
        if (save) rec.stop();
        else {
          rec.ondataavailable = null;
          rec.onstop = null;
          rec.stop();
          chunksRef.current = [];
        }
      } catch {
        /* ignore */
      }
    }
    recorderRef.current = null;
    stopTracks(streamsRef.current.game);
    stopTracks(streamsRef.current.mic);
    stopTracks(streamsRef.current.mixed);
    streamsRef.current = {};
    if (gameVideoRef.current) gameVideoRef.current.srcObject = null;
    setRecording(false);
  };

  const compositeLoop = () => {
    const canvas = canvasRef.current;
    const game = gameVideoRef.current;
    if (!canvas || !game) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    const gw = game.videoWidth || 1280;
    const gh = game.videoHeight || 720;
    if (canvas.width !== gw || canvas.height !== gh) {
      canvas.width = gw;
      canvas.height = gh;
    }
    ctx.drawImage(game, 0, 0, canvas.width, canvas.height);
    rafRef.current = requestAnimationFrame(compositeLoop);
  };

  const startRecording = async () => {
    if (!window.xclient?.getRecordingSavePath || !sourceId) {
      onStatus?.('Pick a capture source first');
      return;
    }
    setBusy(true);
    try {
      await refreshSources();
      const gameConstraints = {
        audio: false,
        video: {
          mandatory: {
            chromeMediaSource: 'desktop',
            chromeMediaSourceId: sourceId,
          },
        },
      } as unknown as MediaStreamConstraints;
      const gameStream = await navigator.mediaDevices.getUserMedia(gameConstraints);
      streamsRef.current.game = gameStream;
      if (gameVideoRef.current) {
        gameVideoRef.current.srcObject = gameStream;
        await gameVideoRef.current.play().catch(() => undefined);
      }

      let micStream: MediaStream | undefined;
      if (includeMic) {
        try {
          micStream = await navigator.mediaDevices.getUserMedia({
            audio: micId ? { deviceId: { exact: micId } } : true,
            video: false,
          });
          streamsRef.current.mic = micStream;
        } catch {
          onStatus?.('Microphone unavailable, recording video only');
        }
      }

      const canvas = canvasRef.current;
      if (!canvas) throw new Error('Canvas missing');
      compositeLoop();
      // Wait a frame so canvas has content.
      await new Promise((r) => requestAnimationFrame(() => r(null)));

      const canvasStream = canvas.captureStream(30);
      const tracks: MediaStreamTrack[] = [...canvasStream.getVideoTracks()];
      if (micStream) tracks.push(...micStream.getAudioTracks());
      const mixed = new MediaStream(tracks);
      streamsRef.current.mixed = mixed;

      const mime = MediaRecorder.isTypeSupported('video/webm;codecs=vp9,opus')
        ? 'video/webm;codecs=vp9,opus'
        : MediaRecorder.isTypeSupported('video/webm;codecs=vp8,opus')
          ? 'video/webm;codecs=vp8,opus'
          : 'video/webm';
      chunksRef.current = [];
      const recorder = new MediaRecorder(mixed, { mimeType: mime, videoBitsPerSecond: 8_000_000 });
      recorder.ondataavailable = (e) => {
        if (e.data && e.data.size > 0) chunksRef.current.push(e.data);
      };
      recorder.onstop = async () => {
        try {
          const blob = new Blob(chunksRef.current, { type: mime });
          chunksRef.current = [];
          const save = await window.xclient!.getRecordingSavePath!({ ext: 'webm' });
          if (!save?.path) throw new Error('No save path');
          const buf = await blob.arrayBuffer();
          const ok = await window.xclient!.writeRecordingFile!({ path: save.path, data: buf });
          if (ok?.ok) {
            onStatus?.(`Saved recording → ${save.path}`);
            setRecDir(save.dir || recDir);
          } else {
            onStatus?.(ok?.message || 'Failed to write recording');
          }
        } catch (err) {
          onStatus?.(err instanceof Error ? err.message : 'Failed to save recording');
        } finally {
          stopTracks(streamsRef.current.game);
          stopTracks(streamsRef.current.mic);
          stopTracks(streamsRef.current.mixed);
          streamsRef.current = {};
          cancelAnimationFrame(rafRef.current);
          setRecording(false);
          setBusy(false);
        }
      };
      recorderRef.current = recorder;
      recorder.start(1000);
      startedAtRef.current = Date.now();
      setElapsed(0);
      setRecording(true);
      recordingRef.current = true;
      onStatus?.('Recording…');
    } catch (err) {
      stopAll(false);
      onStatus?.(err instanceof Error ? err.message : 'Could not start recording');
    } finally {
      setBusy(false);
    }
  };

  const stopRecording = () => {
    const rec = recorderRef.current;
    if (rec && rec.state !== 'inactive') {
      rec.stop();
    } else {
      stopAll(false);
    }
  };

  startRef.current = startRecording;
  stopRef.current = stopRecording;

  const fmt = (s: number) => {
    const m = Math.floor(s / 60);
    const r = s % 60;
    return `${m}:${r.toString().padStart(2, '0')}`;
  };

  if (titlebar) {
    return (
      <div className="titlebar-recording" aria-label="Gameplay recording">
        {!recording ? (
          <button
            type="button"
            className="titlebar-rec-btn"
            disabled={busy || !window.xclient?.listRecordingSources}
            onClick={() => void startRecording()}
            title="Start gameplay recording"
          >
            {busy ? '…' : 'Record'}
          </button>
        ) : (
          <button
            type="button"
            className="titlebar-rec-btn titlebar-rec-btn--live"
            onClick={stopRecording}
            title="Stop and save recording"
          >
            <span className="titlebar-rec-dot" aria-hidden />
            Stop {fmt(elapsed)}
          </button>
        )}
        <video ref={gameVideoRef} muted playsInline style={{ display: 'none' }} />
        <canvas ref={canvasRef} style={{ display: 'none' }} />
      </div>
    );
  }

  return (
    <div className={`recording-panel${compact ? ' recording-panel-compact' : ''}`}>
      {!compact && (
        <>
          <div className="settings-row">
            <div className="settings-row-copy">
              <strong>Capture source</strong>
              <span>Prefer the Minecraft window when the game is open.</span>
            </div>
            <div className="recording-controls">
              <select
                className="settings-select"
                value={sourceId}
                onChange={(e) => setSourceId(e.target.value)}
                disabled={recording}
              >
                {sources.length === 0 && <option value="">No sources found. Refresh</option>}
                {sources.map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.name}
                  </option>
                ))}
              </select>
              <button type="button" className="btn btn-ghost" disabled={recording || busy} onClick={() => void refreshSources()}>
                Refresh
              </button>
            </div>
          </div>

          <div className="settings-row">
            <div className="settings-row-copy">
              <strong>Microphone</strong>
              <span>Included in the recording audio track.</span>
            </div>
            <div className="recording-controls">
              <label className="recording-check">
                <input
                  type="checkbox"
                  checked={includeMic}
                  disabled={recording}
                  onChange={(e) => setIncludeMic(e.target.checked)}
                />
                Use mic
              </label>
              <select
                className="settings-select"
                value={micId}
                onChange={(e) => setMicId(e.target.value)}
                disabled={recording || !includeMic}
              >
                {mics.map((m) => (
                  <option key={m.deviceId} value={m.deviceId}>
                    {m.label}
                  </option>
                ))}
              </select>
            </div>
          </div>

          <div className="settings-row settings-row-stack">
            <div className="settings-row-copy">
              <strong>Save folder</strong>
              <span className="settings-path">{recDir || '%APPDATA%\\.xclient\\recordings'}</span>
            </div>
            <button
              type="button"
              className="btn btn-ghost"
              onClick={() => void window.xclient?.openRecordingsFolder?.()}
            >
              Open folder
            </button>
          </div>
        </>
      )}

      {!devicesOnly && (
        <div className="settings-row">
          <div className="settings-row-copy">
            <strong>{recording ? `Recording ${fmt(elapsed)}` : 'Gameplay recording'}</strong>
            <span>
              {compact
                ? 'Captures Minecraft + mic.'
                : 'Use the title-bar Record button anytime. Device options above apply to captures.'}
            </span>
          </div>
          <div className="recording-controls">
            {compact && (
              <button type="button" className="btn btn-ghost" disabled={recording || busy} onClick={() => void refreshSources()}>
                Sources
              </button>
            )}
            {!recording ? (
              <button
                type="button"
                className="btn btn-primary"
                disabled={busy || !sourceId || !window.xclient?.listRecordingSources}
                onClick={() => void startRecording()}
              >
                {busy ? 'Starting…' : 'Start'}
              </button>
            ) : (
              <button type="button" className="btn btn-ghost" onClick={stopRecording}>
                Stop & save
              </button>
            )}
          </div>
        </div>
      )}

      {/* Hidden compositor: only the active capture owner mounts these */}
      {!devicesOnly && (
        <>
          <video ref={gameVideoRef} muted playsInline style={{ display: 'none' }} />
          <canvas ref={canvasRef} style={{ display: 'none' }} />
        </>
      )}
    </div>
  );
}
