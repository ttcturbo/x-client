export type ModSource = 'modrinth' | 'curseforge' | 'fabric' | 'local';

export type CategoryDef = {
  id: string;
  label: string;
  source: ModSource;
  /** Modrinth facet category slug when applicable */
  modrinthSlug?: string;
  /** Modrinth project type: defaults to mod. Resource packs only browse under their own category. */
  projectType?: 'mod' | 'resourcepack';
};

export const SOURCES: Array<{ id: ModSource | 'all'; label: string; hint: string }> = [
  { id: 'all', label: 'All Sources', hint: 'Browse every catalog' },
  { id: 'modrinth', label: 'Modrinth', hint: 'Open source catalog' },
  { id: 'curseforge', label: 'CurseForge', hint: 'CurseForge client mods' },
  { id: 'fabric', label: 'Fabric', hint: 'Fabric API & ecosystem' },
  { id: 'local', label: 'Your Files', hint: 'Custom jars & packs' },
];

export const CATEGORIES: CategoryDef[] = [
  // Resource packs: only browsable via this category (not mixed into All / mod categories)
  {
    id: 'mr-resourcepacks',
    label: 'Resource Packs',
    source: 'modrinth',
    projectType: 'resourcepack',
  },
  // Modrinth mods
  { id: 'mr-optimization', label: 'Optimization', source: 'modrinth', modrinthSlug: 'optimization' },
  { id: 'mr-utility', label: 'Utility', source: 'modrinth', modrinthSlug: 'utility' },
  { id: 'mr-decoration', label: 'Decoration', source: 'modrinth', modrinthSlug: 'decoration' },
  { id: 'mr-magic', label: 'Magic', source: 'modrinth', modrinthSlug: 'magic' },
  { id: 'mr-adventure', label: 'Adventure', source: 'modrinth', modrinthSlug: 'adventure' },
  { id: 'mr-technology', label: 'Technology', source: 'modrinth', modrinthSlug: 'technology' },
  { id: 'mr-library', label: 'Library', source: 'modrinth', modrinthSlug: 'library' },
  { id: 'mr-misc', label: 'Miscellaneous', source: 'modrinth', modrinthSlug: 'misc' },
  { id: 'mr-qosl', label: 'QoL', source: 'modrinth', modrinthSlug: 'utility' },
  // CurseForge-style
  { id: 'cf-performance', label: 'Performance', source: 'curseforge' },
  { id: 'cf-map-info', label: 'Map & Information', source: 'curseforge' },
  { id: 'cf-cosmetic', label: 'Cosmetic', source: 'curseforge' },
  { id: 'cf-armor', label: 'Armor & Tools', source: 'curseforge' },
  { id: 'cf-world-gen', label: 'World Gen', source: 'curseforge' },
  { id: 'cf-storage', label: 'Storage', source: 'curseforge' },
  { id: 'cf-magic', label: 'Magic & Spells', source: 'curseforge' },
  { id: 'cf-player', label: 'Player Transport', source: 'curseforge' },
  // Fabric ecosystem
  { id: 'fb-api', label: 'Fabric API', source: 'fabric' },
  { id: 'fb-sodium', label: 'Rendering', source: 'fabric' },
  { id: 'fb-hud', label: 'HUD & Overlay', source: 'fabric' },
  { id: 'fb-controls', label: 'Controls', source: 'fabric' },
  { id: 'fb-visual', label: 'Visual Tweaks', source: 'fabric' },
  { id: 'fb-audio', label: 'Audio', source: 'fabric' },
];

export const CLIENT_SIDE_FILTER = 'client' as const;
