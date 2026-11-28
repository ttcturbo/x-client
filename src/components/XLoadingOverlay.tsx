import { useEffect, useRef, useState } from 'react';
import { HeroX } from './HeroX';

type Props = {
  label?: string;
  variant?: 'boot' | 'launch';
  fading?: boolean;
  /** 0–100 progress for the loading bar */
  progress?: number;
  /** Shown on launch overlay: cancels in-progress start */
  onCancel?: () => void;
  cancelLabel?: string;
  /** Shown on launch overlay: hides the overlay while the game keeps starting */
  onDismiss?: () => void;
  /**
   * Keep the bar moving between real progress updates: climbs from `from` to `to` over `ms`.
   * Lives here (not in App) so the climb only re-renders this overlay.
   */
  creep?: { from: number; to: number; ms: number; ease?: 'linear' | 'out' };
};

function creepAt(creep: NonNullable<Props['creep']>, elapsed: number) {
  const t = Math.min(1, elapsed / creep.ms);
  const k = creep.ease === 'out' ? 1 - (1 - t) ** 3 : t;
  return creep.from + (creep.to - creep.from) * k;
}

/** Simple dark loading screen: X + smooth progress bar + percentage */
export function XLoadingOverlay({
  label = 'Loading…',
  variant = 'boot',
  fading = false,
  progress = 0,
  onCancel,
  cancelLabel = 'Cancel',
  onDismiss,
  creep,
}: Props) {
  const progressRef = useRef(progress);
  progressRef.current = progress;
  const creepRef = useRef(creep);
  creepRef.current = creep;
  const [display, setDisplay] = useState(0);

  // One loop for the overlay's lifetime: eases the bar toward max(real progress, creep).
  useEffect(() => {
    const started = performance.now();
    let current = 0;
    let frame = 0;
    const tick = (now: number) => {
      const c = creepRef.current;
      const target = Math.max(0, Math.min(100, Math.max(progressRef.current, c ? creepAt(c, now - started) : 0)));
      const next = Math.abs(target - current) < 0.08 ? target : current + (target - current) * 0.14;
      if (Math.abs(next - current) > 0.01) {
        current = next;
        setDisplay(next);
      }
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, []);

  const pct = Math.round(display);

  return (
    <div
      className={`x-load-overlay x-load-overlay--${variant}${fading ? ' x-load-overlay--fade-out' : ''}`}
      role="status"
      aria-live="polite"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={pct}
    >
      {variant === 'launch' && onDismiss ? (
        <button
          type="button"
          className="x-load-dismiss"
          onClick={onDismiss}
          title="Back to launcher (Minecraft keeps starting)"
          aria-label="Back to launcher"
        >
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M6 6l12 12M18 6L6 18" />
          </svg>
        </button>
      ) : null}
      <div className="x-load-simple">
        <HeroX className="x-load-simple-mark" clean />
        <p className="x-load-simple-label">{label}</p>
        <div className="x-load-bar-wrap">
          <div className="x-load-bar">
            <div
              className="x-load-bar-fill"
              style={{ transform: `scaleX(${Math.max(0, Math.min(1, display / 100))})` }}
            />
          </div>
          <span className="x-load-percent">{pct}%</span>
        </div>
        {variant === 'launch' && onCancel ? (
          <button type="button" className="x-load-cancel" onClick={onCancel}>
            {cancelLabel}
          </button>
        ) : null}
      </div>
    </div>
  );
}
