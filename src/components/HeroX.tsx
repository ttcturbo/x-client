import { useId } from 'react';
import { X_PATH_D as PATH_D, X_SLITS as SLITS } from '../data/xMark';

type Props = {
  className?: string;
  /** Skip the soft outer glow (small marks, e.g. the sidebar logo) */
  clean?: boolean;
  /** Sword shine clipped strictly to the X glyph */
  shine?: boolean;
};

/** Neon X matching the exe icon; every colour follows --accent* (and rainbow mode). */
export function HeroX({ className, clean = false, shine = false }: Props) {
  const uid = useId().replace(/:/g, '');
  const body = `xBody-${uid}`;
  const clip = `xClip-${uid}`;
  const shineGrad = `xShine-${uid}`;
  const glow = `xGlow-${uid}`;

  return (
    <div className={className} aria-hidden>
      <svg
        className={`hero-x-svg${shine ? ' hero-x-svg--lit' : ''}`}
        viewBox={clean ? '80 80 864 864' : '0 0 1024 1024'}
        fill="none"
        xmlns="http://www.w3.org/2000/svg"
        color="var(--accent)"
      >
        <defs>
          {!clean && (
            <filter id={glow} x="-30%" y="-30%" width="160%" height="160%">
              <feGaussianBlur stdDeviation="22" />
            </filter>
          )}

          <linearGradient id={body} x1="140" y1="150" x2="900" y2="880" gradientUnits="userSpaceOnUse">
            <stop stopColor="color-mix(in srgb, var(--accent-bright) 70%, var(--accent))" />
            <stop offset="0.5" stopColor="var(--accent)" />
            <stop offset="1" stopColor="color-mix(in srgb, var(--accent) 80%, var(--accent-deep))" />
          </linearGradient>

          <clipPath id={clip}>
            <path d={PATH_D} />
          </clipPath>

          {shine && (
            <linearGradient id={shineGrad} x1="0" y1="0" x2="1" y2="0">
              <stop offset="0%" stopColor="#fff" stopOpacity="0" />
              <stop offset="40%" stopColor="#fff" stopOpacity="0" />
              <stop offset="47%" stopColor="#fff" stopOpacity="0.25" />
              <stop offset="50%" stopColor="#fff" stopOpacity="1" />
              <stop offset="53%" stopColor="var(--accent-bright)" stopOpacity="0.55" />
              <stop offset="60%" stopColor="#fff" stopOpacity="0" />
              <stop offset="100%" stopColor="#fff" stopOpacity="0" />
            </linearGradient>
          )}
        </defs>

        {!clean && (
          <path d={PATH_D} fill="var(--accent)" opacity="0.55" filter={`url(#${glow})`} />
        )}

        <path
          d={PATH_D}
          fill={`url(#${body})`}
          stroke="color-mix(in srgb, var(--accent-bright) 55%, white)"
          strokeWidth="12"
          strokeLinejoin="miter"
        />

        <g clipPath={`url(#${clip})`}>
          {SLITS.map((d) => (
            <path
              key={d}
              d={d}
              fill="color-mix(in srgb, var(--accent-deep) 45%, #050508)"
              stroke="color-mix(in srgb, var(--accent-bright) 60%, white)"
              strokeWidth="5"
              strokeLinejoin="round"
            />
          ))}
        </g>

        {shine && (
          <g clipPath={`url(#${clip})`} className="x-shine-clip">
            <rect
              className="x-shine-sweep"
              x="-340"
              y="-80"
              width="600"
              height="1200"
              fill={`url(#${shineGrad})`}
              transform="skewX(-22)"
            />
          </g>
        )}
      </svg>
    </div>
  );
}
