import type { MsProfile } from '../types/xclient';
import { DiscStudio } from './DiscStudio';
import { TotemStudio } from './TotemStudio';
import { VideoHudCard } from './VideoHudCard';

type Props = {
  account: MsProfile | null;
  onStatus?: (message: string) => void;
};

export function TotemsView({ account, onStatus }: Props) {
  return (
    <div className="totems-page">
      <header className="totems-page-head">
        <div>
          <h2>Totem/discs</h2>
          <p>
            Replace the totem of undying and music disc songs in-game. Press F3+T if Minecraft is already open.
          </p>
        </div>
      </header>

      <section className="totems-page-card" aria-labelledby="totem-section-title">
        <h3 id="totem-section-title" className="skins-recent-label">
          Totem
        </h3>
        <TotemStudio account={account} onStatus={onStatus} />
      </section>

      <section className="totems-page-card discs-wide" aria-labelledby="video-hud-title">
        <h3 id="video-hud-title" className="skins-recent-label">
          Video HUD
        </h3>
        <VideoHudCard onStatus={onStatus} />
      </section>

      <section className="totems-page-card discs-wide" aria-labelledby="disc-section-title">
        <h3 id="disc-section-title" className="skins-recent-label">
          Discs
        </h3>
        <DiscStudio onStatus={onStatus} />
      </section>
    </div>
  );
}
