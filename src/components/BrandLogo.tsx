import { HeroX } from './HeroX';

type Props = {
  className?: string;
  size?: number;
  alt?: string;
};

/** Accent-aware brand mark (SVG X follows --accent / rainbow). */
export function BrandLogo({ className, size = 48, alt = 'X Client logo' }: Props) {
  return (
    <div
      className={className}
      role="img"
      aria-label={alt}
      style={{ width: size, height: size }}
    >
      <HeroX className="brand-mark-x" clean />
    </div>
  );
}
