import type { Profile } from '../hooks/useLibrary';
import { useMinecraftVersions } from '../hooks/useMinecraftVersions';
import { SelectMenu } from './SelectMenu';

type Props = {
  title: string;
  profile: Profile;
  profiles: Profile[];
  onProfileChange: (patch: Partial<Profile>) => void;
  onSelectProfile: (id: string) => void;
  search?: string;
  onSearchChange?: (q: string) => void;
  showSearch?: boolean;
  searchPlaceholder?: string;
};

export function TopBar({
  title,
  profile,
  profiles,
  onProfileChange,
  onSelectProfile,
  search = '',
  onSearchChange,
  showSearch = false,
  searchPlaceholder = 'Search…',
}: Props) {
  const { versions, loading } = useMinecraftVersions();
  const version = versions.find((v) => v.id === profile.mcVersion);
  const loaders = version?.loaders ?? ['fabric', 'forge', 'neoforge', 'quilt', 'vanilla'];

  // Keep a custom/unknown profile version visible even if not in the list yet
  const releaseOptions = versions
    .filter((v) => v.type === 'release')
    .map((v) => ({ value: v.id, label: v.id }));
  const snapshotOptions = versions
    .filter((v) => v.type === 'snapshot')
    .map((v) => ({ value: v.id, label: v.id }));
  const legacyOptions = versions
    .filter((v) => v.type === 'old_beta' || v.type === 'old_alpha')
    .map((v) => ({ value: v.id, label: v.id }));

  if (
    profile.mcVersion &&
    !versions.some((v) => v.id === profile.mcVersion)
  ) {
    releaseOptions.unshift({ value: profile.mcVersion, label: `${profile.mcVersion} (saved)` });
  }

  return (
    <header className="topbar">
      {title ? <h2>{title}</h2> : <span />}
      <div className="topbar-actions">
        {showSearch && onSearchChange && (
          <div className="search">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
              <circle cx="11" cy="11" r="7" />
              <path d="M20 20l-3-3" />
            </svg>
            <input
              value={search}
              onChange={(e) => onSearchChange(e.target.value)}
              placeholder={searchPlaceholder}
              aria-label={searchPlaceholder}
            />
          </div>
        )}

        <SelectMenu
          id="launch-profile"
          label="Profile"
          value={profile.id}
          options={profiles.map((p) => ({
            value: p.id,
            label: p.name,
          }))}
          onChange={onSelectProfile}
        />

        <SelectMenu
          id="mc-version"
          label={loading ? 'MC…' : 'MC'}
          value={profile.mcVersion}
          searchable
          groups={[
            { label: `Releases (${releaseOptions.length})`, options: releaseOptions },
            { label: `Snapshots (${snapshotOptions.length})`, options: snapshotOptions },
            ...(legacyOptions.length
              ? [{ label: `Legacy (${legacyOptions.length})`, options: legacyOptions }]
              : []),
          ]}
          onChange={(next) => {
            const v = versions.find((x) => x.id === next);
            const loaderStillOk = v?.loaders.includes(profile.loader as never);
            onProfileChange({
              mcVersion: next,
              loader: loaderStillOk ? profile.loader : (v?.loaders[0] ?? 'fabric'),
            });
          }}
        />

        <SelectMenu
          id="loader"
          label="Loader"
          value={profile.loader}
          options={loaders.map((l) => ({
            value: l,
            label: l.charAt(0).toUpperCase() + l.slice(1),
          }))}
          onChange={(loader) => onProfileChange({ loader })}
        />
      </div>
    </header>
  );
}
