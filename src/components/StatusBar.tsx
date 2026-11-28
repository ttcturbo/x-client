import type { Profile } from '../hooks/useLibrary';
import { formatPlaytime, usePlaytime } from '../hooks/usePlaytime';
import type { MsProfile } from '../types/xclient';

type Props = {
  status: string;
  account: MsProfile | null;
  profile: Profile;
  gameRunning: boolean;
  launching: boolean;
};

/** Bottom bar. Owns the playtime timer so its 1s tick only re-renders this, not the whole app. */
export function StatusBar({ status, account, profile, gameRunning, launching }: Props) {
  const playtime = usePlaytime(profile.id, gameRunning);
  return (
    <footer className="status-bar">
      <span className={`dot${gameRunning ? ' running' : launching ? ' launching' : ''}`} aria-hidden />
      <span>{status}</span>
      <span style={{ marginLeft: 'auto' }}>
        {account ? account.name : 'Not signed in'} · {profile.name} · {formatPlaytime(playtime.totalMs)}
        {gameRunning ? ` · session ${formatPlaytime(playtime.sessionMs)}` : ''} · MC {profile.mcVersion} ·{' '}
        {profile.loader} · {profile.memoryMaxGb ?? 4} GB
      </span>
    </footer>
  );
}
