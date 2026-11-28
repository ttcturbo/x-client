/** One open Minecraft and the account playing it (uuid without dashes). */
export type RunningGame = { pid: number; uuid: string; name: string; main: boolean };

export type ShortcutState = {
  supported: boolean;
  exe?: string;
  desktop: boolean;
  startMenu: boolean;
};

export type AppUpdateState = {
  status: 'idle' | 'checking' | 'current' | 'downloading' | 'ready' | 'error';
  current?: string | null;
  latest?: string | null;
  progress?: number;
  message?: string;
};

export type LaunchPayload = {
  mcVersion: string;
  loader: string;
  /** Saved account to play as (defaults to the active one). */
  accountId?: string;
  /** Start alongside the game that's already running, sharing its folder and mods. */
  secondInstance?: boolean;
  /** Active launcher profile id: used for playtime tracking */
  profileId?: string;
  /** Max JVM heap, e.g. "4G" or "4096M" */
  memoryMax?: string;
  /** Min JVM heap, e.g. "1G" */
  memoryMin?: string;
  /** Auto-join this multiplayer address on launch (host or host:port) */
  serverAddress?: string;
  serverName?: string;
  javaArgs?: string;
  envVars?: string;
  preLaunchHook?: string;
  wrapperCommand?: string;
  postExitHook?: string;
  library: Array<{
    id: string;
    kind: string;
    filePath?: string;
    fileName?: string;
    enabled?: boolean;
    source?: string;
    title?: string;
    loader?: string;
    version?: string;
    /** On this profile. owned + enabled false = turned off by the player, so launch won't re-add it as a dependency. */
    owned?: boolean;
  }>;
};

export type ScreenshotInfo = {
  name: string;
  size: number;
  /** ms since epoch: from Minecraft's file name, else the file's modified time */
  takenAt: number;
  /** xcshot:// URL the renderer can use as an <img> src */
  url: string;
};

export type ShaderPackInfo = {
  /** File or folder name inside shaderpacks */
  name: string;
  size: number;
  /** Unzipped pack folder rather than a .zip */
  folder: boolean;
  addedAt: number;
};

export type ShaderList = {
  ok: boolean;
  dir: string;
  packs: ShaderPackInfo[];
  /** Pack Iris will load, or null when shaders are off */
  active: string | null;
  /** Iris / Sodium jars currently in the mods folder (null when missing) */
  loader: { iris: string | null; sodium: string | null };
  /** Why the last launch couldn't load shaders, and for which MC version */
  loaderProblem?: { mcVersion: string; message: string } | null;
  message?: string;
};

export type GameServer = {
  id: string;
  name: string;
  ip: string;
  icon?: string | null;
};

/** One mod's status when moving a profile to another Minecraft version. */
export type ModVersionRow = {
  id: string;
  kind?: 'mod' | 'resourcepack';
  title: string;
  projectId: string | null;
  /** update: a newer build exists · current: already fits · missing: no build yet · unknown: not on Modrinth */
  status: 'update' | 'current' | 'missing' | 'unknown';
  fromFile: string | null;
  fromVersion: string | null;
  toFile: string | null;
  toVersion: string | null;
  url: string | null;
  sha1: string | null;
};

export type ModVersionCheck = {
  ok: boolean;
  offline?: boolean;
  message?: string;
  mcVersion?: string;
  mods: ModVersionRow[];
  summary?: { update: number; current: number; missing: number; unknown: number };
};

export type PlaytimeInfo = {
  ok?: boolean;
  profileId: string;
  totalMs: number;
  storedMs: number;
  sessionMs: number;
  sessions: number;
  lastPlayedAt: number | null;
  running: boolean;
  message?: string;
};

/** Live HUD prefs + session clock pushed from the main process into the launcher UI. */
export type LiveHudState = {
  fps: boolean;
  armor: boolean;
  keystrokes?: boolean;
  clock: boolean;
  session: boolean;
  coords: boolean;
  ping?: boolean;
  potions?: boolean;
  crosshair?: boolean;
  direction?: boolean;
  compass?: boolean;
  sessionStart: number;
  gameRunning: boolean;
};

export type IncompatibleModRef = {
  title: string;
  slug?: string;
  version?: string;
};

export type IncompatibleIssue = IncompatibleModRef & {
  reason?: string;
};

export type IncompatibleFix = {
  kind?: 'install' | 'update' | 'remove';
  modId: string;
  version?: string;
  label: string;
};

export type IncompatibleModsInfo = {
  title: string;
  subtitle?: string;
  mods: IncompatibleModRef[];
  issues?: IncompatibleIssue[];
  fixes?: IncompatibleFix[];
  detail?: string;
};

export type GameState = {
  running: boolean;
  pid?: number | null;
  crashed?: boolean;
  exitCode?: number | null;
  crashReportPath?: string | null;
  incompatible?: IncompatibleModsInfo | null;
};

export type LogEntry = {
  id: string;
  time: string;
  level: string;
  text: string;
};

export type MsProfile = {
  name: string;
  uuid: string;
  skinUrl?: string | null;
  demo?: boolean;
  xuid?: string;
  active?: boolean;
};

export type AccountInfo = {
  signedIn: boolean;
  profile: MsProfile | null;
  accounts?: MsProfile[];
};

export type JavaRuntimeInfo = {
  component: string;
  label: string;
  major: number;
  javaPath: string;
};

export type JavaStatus = {
  ready: boolean;
  needsDownload: boolean;
  major: number;
  component: string;
  label: string;
  javaPath: string | null;
  localJava?: string | null;
  installed?: JavaRuntimeInfo[];
  message: string;
};

export type JavaInstallProgress = {
  phase: 'resolve' | 'download' | 'done' | string;
  component?: string;
  label?: string;
  percent?: number;
  done?: number;
  total?: number;
  file?: string;
  javaPath?: string;
  message?: string;
};

export type SkinInfo = {
  id: string;
  state: string;
  url: string;
  variant: string;
};

export type CapeInfo = {
  id: string;
  state: string;
  url: string;
  alias: string;
};

export type SkinProfileResult = {
  ok: boolean;
  needsLogin?: boolean;
  message: string;
  name?: string;
  uuid?: string;
  skins?: SkinInfo[];
  capes?: CapeInfo[];
  activeSkin?: SkinInfo | null;
  activeCape?: CapeInfo | null;
  skinUrl?: string | null;
  capeUrl?: string | null;
  preview?: {
    avatar: string | null;
    body: string | null;
    bust: string | null;
  };
};

export type CosmeticLibraryItem = {
  id: string;
  kind: 'skin' | 'cape';
  title: string;
  filePath: string;
  source?: string;
  projectId?: string | null;
  addedAt?: number;
  /** Starred: shown in Favorites and never pruned from the library */
  favorite?: boolean;
  /** Skin model this skin was last worn with */
  variant?: 'classic' | 'slim';
  dataUrl: string;
};

export type TotemSoundInfo = {
  id: string;
  name: string;
  preview?: string | null;
  custom?: boolean;
};

export type DiscInfo = {
  id: string;
  name: string;
  artist: string;
  color: string;
  icon?: string | null;
  custom?: boolean;
  sourceName?: string | null;
  source?: 'file' | 'youtube' | null;
  playback?: 'jukebox' | 'ears';
  volume?: number;
};

export type DiscState = {
  ok: boolean;
  discs?: DiscInfo[];
  customCount?: number;
  packFolder?: string;
  preview?: string | null;
  message?: string;
};

export type TotemState = {
  ok: boolean;
  enabled?: boolean;
  cancelled?: boolean;
  textureName?: string | null;
  soundName?: string | null;
  soundId?: string | null;
  texturePreview?: string | null;
  /** >1 when texturePreview is a vertical animation strip (the X Client totem) */
  textureFrames?: number;
  xTotem?: boolean;
  soundPreview?: string | null;
  customSaved?: boolean;
  customName?: string | null;
  needsPick?: boolean;
  needsClip?: boolean;
  duration?: number | null;
  clipSeconds?: number;
  clipFile?: string;
  clipName?: string;
  sounds?: TotemSoundInfo[];
  packFolder?: string;
  message?: string;
};

export type XClientAPI = {
  isDesktop: true;
  launchMinecraft: (payload: LaunchPayload) => Promise<{
    ok: boolean;
    launcher?: string;
    gameDir?: string;
    message: string;
    running?: boolean;
    pid?: number | null;
    needsLogin?: boolean;
    needsJavaDownload?: boolean;
    javaMajor?: number;
    javaLabel?: string;
    javaComponent?: string;
    crashed?: boolean;
    incompatible?: IncompatibleModsInfo | null;
    /** Another account's game was started (or refused) alongside an open one. */
    secondInstance?: boolean;
    cancelled?: boolean;
  }>;
  closeMinecraft: (uuid?: string) => Promise<{ ok: boolean; message: string }>;
  cancelLaunch: () => Promise<{ ok: boolean; cancelled?: boolean; message: string }>;
  syncGameLibrary: (payload: LaunchPayload) => Promise<{
    ok: boolean;
    message: string;
    removed?: number;
    copied?: number;
    resourcePacks?: number;
    gameDir?: string;
  }>;
  scanGameLibrary: () => Promise<{
    ok: boolean;
    items?: Array<{
      fileName: string;
      filePath: string;
      diskPath?: string;
      kind: 'mod' | 'resourcepack';
      enabled: boolean;
      size: number;
    }>;
    gameDir?: string;
    message?: string;
  }>;
  removeGameLibraryFiles: (payload: {
    files: Array<{
      fileName?: string;
      filePath?: string;
      kind?: string;
      fileNames?: string[];
      id?: string;
      title?: string;
      projectId?: string;
    }>;
  }) => Promise<{
    ok: boolean;
    message: string;
    removed?: number;
    pending?: number;
    gameDir?: string;
  }>;
  forgetRemovedMods: (payload: {
    id?: string;
    title?: string;
    projectId?: string;
    fileName?: string;
  }) => Promise<{ ok: boolean; message?: string }>;
  installResourcePack: (payload: {
    filePath: string;
    fileName?: string;
    enabled?: boolean;
  }) => Promise<{ ok: boolean; message: string; filePath?: string; fileName?: string }>;
  installModpack: (payload: {
    filePath: string;
    fileName?: string;
  }) => Promise<{
    ok: boolean;
    message: string;
    filePath?: string;
    fileName?: string;
    minecraft?: string | null;
    loader?: string | null;
    downloaded?: number;
    overrides?: number;
    failed?: number;
    kind?: string;
    logs?: string[];
  }>;
  isGameRunning: () => Promise<{ running: boolean }>;
  listServers: () => Promise<{
    ok: boolean;
    servers: GameServer[];
    gameDir?: string;
    message?: string;
  }>;
  addServer: (payload: {
    ip: string;
    name?: string;
    icon?: string;
  }) => Promise<{
    ok: boolean;
    alreadyExists?: boolean;
    servers?: GameServer[];
    message?: string;
  }>;
  /** Turn an in-game X Client feature (mod-menu.json flag) on or off. */
  toggleLiveFeature?: (id: string, enabled: boolean) => Promise<{ ok: boolean }>;
  pushModMenuState: (payload: {
    mods: Array<{
      id: string;
      title: string;
      kind?: string;
      version?: string;
      enabled?: boolean;
      projectId?: string;
    }>;
    gameRunning: boolean;
  }) => Promise<{ ok: boolean }>;
  requestLiveHudState: () => Promise<{ ok: boolean }>;
  onLiveHudState: (callback: (state: LiveHudState) => void) => () => void;
  onModMenuToggleMod: (
    callback: (payload: { id: string; enabled: boolean; reply: string }) => void,
  ) => () => void;
  onModMenuAddAddon: (
    callback: (payload: {
      addon: {
        id: string;
        projectId?: string;
        kind?: string;
        title: string;
        live?: boolean;
      };
      reply: string;
    }) => void,
  ) => () => void;
  replyModMenu: (channel: string, result: unknown) => void;
  getPlaytime: (profileId?: string) => Promise<PlaytimeInfo>;
  getDiscordSettings: () => Promise<{
    ok: boolean;
    enabled: boolean;
    clientId: string;
    connected: boolean;
    inGame: boolean;
    error?: string;
  }>;
  setDiscordSettings: (patch: {
    enabled?: boolean;
    profileName?: string;
    mcVersion?: string;
    loader?: string;
    inGame?: boolean;
  }) => Promise<{
    ok: boolean;
    enabled: boolean;
    clientId: string;
    connected: boolean;
    inGame: boolean;
    error?: string;
  }>;
  getPerformanceSettings?: () => Promise<{
    ok: boolean;
    enabled: boolean;
    installPerfMods: boolean;
    applyVideoSettings: boolean;
    highPriority: boolean;
    minimizeLauncher: boolean;
  }>;
  setPerformanceSettings?: (patch: {
    enabled?: boolean;
    installPerfMods?: boolean;
    applyVideoSettings?: boolean;
    highPriority?: boolean;
    minimizeLauncher?: boolean;
  }) => Promise<{
    ok: boolean;
    enabled: boolean;
    installPerfMods: boolean;
    applyVideoSettings: boolean;
    highPriority: boolean;
    minimizeLauncher: boolean;
    applied?: {
      parkedMods?: string[];
      modsToggledOff?: boolean;
    };
  }>;
  updateDiscordPresence: (partial: {
    profileName?: string;
    mcVersion?: string;
    loader?: string;
    inGame?: boolean;
  }) => Promise<{
    ok: boolean;
    enabled: boolean;
    clientId: string;
    connected: boolean;
    inGame: boolean;
    error?: string;
  }>;
  getLogs: () => Promise<LogEntry[]>;
  clearLogs: () => Promise<{ ok: boolean }>;
  copyLogs?: (payload?: { killOnly?: boolean }) => Promise<{
    ok: boolean;
    killOnly?: boolean;
    lines?: number;
  }>;
  getAppearance?: () => Promise<{
    uiScale: number;
    accentColor: string;
    accentMode: 'solid' | 'rainbow';
    militaryTime?: boolean;
  }>;
  getPrivacy?: () => Promise<{ localOnly: boolean }>;
  setPrivacy?: (patch: { localOnly?: boolean }) => Promise<{ localOnly: boolean }>;
  getStartup?: () => Promise<{ supported: boolean; openAtLogin: boolean }>;
  setStartup?: (openAtLogin: boolean) => Promise<{ supported: boolean; openAtLogin: boolean }>;
  getShortcuts?: () => Promise<ShortcutState>;
  setShortcut?: (which: 'desktop' | 'startMenu', on: boolean) => Promise<ShortcutState>;
  setAppearance?: (patch: {
    uiScale?: number;
    accentColor?: string;
    accentMode?: 'solid' | 'rainbow';
    militaryTime?: boolean;
  }) => Promise<{
    uiScale: number;
    accentColor: string;
    accentMode: 'solid' | 'rainbow';
    militaryTime?: boolean;
  }>;
  publishShareCode?: (payload: { body: string }) => Promise<{
    ok: boolean;
    pasteId?: string;
    host?: string;
    message?: string;
  }>;
  fetchShareCode?: (payload: { pasteId: string }) => Promise<{
    ok: boolean;
    text?: string;
    message?: string;
  }>;
  getLauncherState?: () => Promise<{
    ok: boolean;
    state: {
      savedAt?: number;
      library?: LaunchPayload['library'];
      profiles?: Array<Record<string, unknown>>;
      activeProfileId?: string;
    } | null;
  }>;
  saveLauncherState?: (payload: {
    library?: unknown[];
    profiles?: unknown[];
    activeProfileId?: string;
  }) => Promise<{ ok: boolean; savedAt?: number }>;
  getHudScale?: () => Promise<{ ok: boolean; scale: number }>;
  setHudScale?: (payload: { scale: number }) => Promise<{ ok: boolean; scale: number }>;
  getCrosshairPrefs?: () => Promise<{
    ok: boolean;
    enabled: boolean;
    prefs: {
      style: 'cross' | 'dot' | 'circle' | 'crossdot' | string;
      color: string;
      size: number;
      gap: number;
      thickness: number;
      outline: boolean;
      dot?: boolean;
      dynamic?: boolean;
      showInF5?: boolean;
    };
  }>;
  setCrosshairPrefs?: (payload: {
    enabled?: boolean;
    prefs?: Partial<{
      style: string;
      color: string;
      size: number;
      gap: number;
      thickness: number;
      outline: boolean;
      dot: boolean;
      dynamic: boolean;
      showInF5: boolean;
    }>;
    style?: string;
    color?: string;
    size?: number;
    gap?: number;
    thickness?: number;
    outline?: boolean;
  }) => Promise<{
    ok: boolean;
    enabled: boolean;
    prefs: {
      style: string;
      color: string;
      size: number;
      gap: number;
      thickness: number;
      outline: boolean;
    };
  }>;
  loginMicrosoft: () => Promise<{
    ok: boolean;
    message: string;
    profile?: MsProfile;
    accounts?: MsProfile[];
  }>;
  logoutMicrosoft: () => Promise<{
    ok: boolean;
    message: string;
    signedIn?: boolean;
    profile?: MsProfile | null;
    accounts?: MsProfile[];
  }>;
  getAccount: () => Promise<AccountInfo>;
  switchAccount: (uuid: string) => Promise<{
    ok: boolean;
    message: string;
    signedIn?: boolean;
    profile?: MsProfile | null;
    accounts?: MsProfile[];
  }>;
  removeAccount: (uuid: string) => Promise<{
    ok: boolean;
    message: string;
    signedIn?: boolean;
    profile?: MsProfile | null;
    accounts?: MsProfile[];
  }>;
  pickFiles: (opts?: {
    title?: string;
    filters?: Array<{ name: string; extensions: string[] }>;
  }) => Promise<Array<{ path: string; name: string; size: number }>>;
  exportLibraryZip: (payload: {
    kind: 'mods' | 'resourcepacks';
    mode: 'export' | 'share';
  }) => Promise<{
    ok: boolean;
    cancelled?: boolean;
    path?: string;
    count?: number;
    kind?: 'mods' | 'resourcepacks';
    mode?: 'export' | 'share';
    message: string;
  }>;
  getGameDir: () => Promise<string>;
  /** Accent-tinted PNG data URL for the window / taskbar icon */
  setWindowIcon: (pngDataUrl: string) => Promise<{ ok: boolean }>;
  /** Open the always-on-top video HUD over the game (YouTube or a direct video URL). */
  playVideoHud: (url: string) => Promise<{ ok: boolean; message: string }>;
  stopVideoHud: () => Promise<{ ok: boolean; message: string }>;
  listScreenshots: () => Promise<{
    ok: boolean;
    dir: string;
    shots: ScreenshotInfo[];
    message?: string;
  }>;
  openScreenshotsFolder: () => Promise<{ ok: boolean; message: string }>;
  openScreenshot: (name: string) => Promise<{ ok: boolean; message: string }>;
  revealScreenshot: (name: string) => Promise<{ ok: boolean; message: string }>;
  listShaders: () => Promise<ShaderList>;
  /** null turns shaders off */
  setActiveShader: (name: string | null) => Promise<{ ok: boolean; message: string }>;
  importShaders: () => Promise<{ ok: boolean; added: string[]; message: string }>;
  addShaderFiles: (paths: string[]) => Promise<{ ok: boolean; added: string[]; message: string }>;
  /** Download the newest Iris build of a Modrinth shader project into shaderpacks */
  downloadShader: (projectId: string) => Promise<{ ok: boolean; name?: string; message: string }>;
  removeShader: (name: string) => Promise<{ ok: boolean; message: string }>;
  openShadersFolder: () => Promise<{ ok: boolean; message: string }>;
  /** Download (or re-enable) Iris + a matching Sodium for this Minecraft version now */
  installIris?: (payload: { mcVersion: string; loader: string }) => Promise<{ ok: boolean; message: string }>;
  /** Disk path of a dropped File (Electron removed File.path) */
  pathForFile: (file: File) => string;
  onScreenshotsChanged: (callback: () => void) => () => void;
  getJavaStatus: (mcVersion: string) => Promise<JavaStatus>;
  listJavaRuntimes: () => Promise<{ installed: JavaRuntimeInfo[] }>;
  installJava: (payload: { major: number }) => Promise<{
    ok: boolean;
    alreadyInstalled?: boolean;
    component?: string;
    label?: string;
    major?: number;
    javaPath?: string;
    message: string;
  }>;
  getSkinProfile: () => Promise<SkinProfileResult>;
  uploadSkin: (payload: {
    filePath: string;
    variant?: 'classic' | 'slim';
  }) => Promise<SkinProfileResult>;
  setSkinFromUrl: (payload: {
    url: string;
    variant?: 'classic' | 'slim';
  }) => Promise<SkinProfileResult>;
  fetchPlayerSkin: (payload: {
    name: string;
    variant?: 'classic' | 'slim';
    apply?: boolean;
  }) => Promise<
    SkinProfileResult & {
      playerName?: string;
      uuid?: string;
      skinUrl?: string;
      headUrl?: string;
      previewUrl?: string;
      entry?: CosmeticLibraryItem;
      skins?: CosmeticLibraryItem[];
      capes?: CosmeticLibraryItem[];
    }
  >;
  resetSkin: () => Promise<SkinProfileResult>;
  activateCape: (capeId: string) => Promise<SkinProfileResult>;
  hideCape: () => Promise<SkinProfileResult>;
  listCosmetics: () => Promise<{
    ok: boolean;
    skins: CosmeticLibraryItem[];
    capes: CosmeticLibraryItem[];
    message?: string;
  }>;
  importCosmeticFile: (payload: {
    kind: 'skin' | 'cape';
    filePath: string;
    title?: string;
    source?: string;
  }) => Promise<{
    ok: boolean;
    message: string;
    entry?: CosmeticLibraryItem;
    skins?: CosmeticLibraryItem[];
    capes?: CosmeticLibraryItem[];
  }>;
  removeCosmetic: (payload: {
    id: string;
    kind: 'skin' | 'cape';
  }) => Promise<{
    ok: boolean;
    message: string;
    skins?: CosmeticLibraryItem[];
    capes?: CosmeticLibraryItem[];
  }>;
  importCosmeticFromModrinth: (payload: {
    projectId: string;
    kind: 'skin' | 'cape';
    title?: string;
  }) => Promise<{
    ok: boolean;
    message: string;
    entry?: CosmeticLibraryItem;
    filePath?: string;
    skins?: CosmeticLibraryItem[];
    capes?: CosmeticLibraryItem[];
  }>;
  updateCosmetic?: (payload: {
    id: string;
    kind: 'skin' | 'cape';
    favorite?: boolean;
    variant?: 'classic' | 'slim';
    title?: string;
  }) => Promise<{
    ok: boolean;
    message: string;
    skins?: CosmeticLibraryItem[];
    capes?: CosmeticLibraryItem[];
  }>;
  importCosmeticFromUrl: (payload: {
    kind: 'skin' | 'cape';
    url: string;
    title?: string;
    source?: string;
    variant?: 'classic' | 'slim';
  }) => Promise<{
    ok: boolean;
    message: string;
    entry?: CosmeticLibraryItem;
    filePath?: string;
    skins?: CosmeticLibraryItem[];
    capes?: CosmeticLibraryItem[];
  }>;
  browseSkindex: (payload?: {
    query?: string;
    page?: number;
    limit?: number;
    kind?: 'skin' | 'cape';
  }) => Promise<{
    ok: boolean;
    items: Array<{
      id: string;
      skinId: string;
      title: string;
      description: string;
      textureUrl: string;
      iconUrl?: string;
      kind: 'skin' | 'cape';
      source: string;
      pageUrl?: string;
      filePath?: string;
    }>;
    total: number;
    page?: number;
    hasMore?: boolean;
    message?: string;
  }>;
  wearSharedCape: (payload: {
    filePath: string;
    capeId?: string;
    title?: string;
    uuid?: string;
  }) => Promise<{ ok: boolean; message: string; url?: string }>;
  clearSharedCape: (payload?: { uuid?: string }) => Promise<{ ok: boolean; message: string }>;
  /** Moderation result for the last cape shared with other players. */
  /** The X Client custom cape you're wearing (data URL), or null when none is worn. */
  getActiveCustomCape?: () => Promise<{ ok: boolean; dataUrl: string | null; message?: string }>;
  getCapeReviewStatus?: () => Promise<{ ok: boolean; status: 'pending' | 'approved' | 'denied' | 'revoked' | null; reason: string | null; message?: string }>;
  getCapeSyncState: () => Promise<{
    ok: boolean;
    activeCapeId?: string | null;
    activeFilePath?: string | null;
    publishedUrl?: string | null;
    configured?: boolean;
    message?: string;
  }>;
  getTotem: () => Promise<TotemState>;
  setXClientTotem: () => Promise<TotemState>;
  setTotemTexture: (payload: {
    filePath: string;
    title?: string;
  }) => Promise<TotemState>;
  exportTotemTexture: () => Promise<TotemState>;
  /** Installed resource packs that contain a totem texture. */
  listPackTotems?: () => Promise<{
    ok: boolean;
    message?: string;
    packs: Array<{ filePath: string; fileName: string; title: string; preview: string; frames: number }>;
  }>;
  setTotemFromSkin: (payload: {
    url: string;
    title?: string;
  }) => Promise<TotemState>;
  setTotemSound: (payload: {
    filePath?: string;
    title?: string;
    builtin?: string;
    clipStart?: number;
  }) => Promise<TotemState>;
  previewTotemClip: (payload: {
    filePath: string;
    clipStart?: number;
  }) => Promise<{ ok: boolean; preview?: string | null; message?: string }>;
  loadTotemAudio: (payload: { filePath: string }) => Promise<{
    ok: boolean;
    mime?: string;
    data?: string;
    message?: string;
  }>;
  clearTotemSound: (payload?: { forget?: boolean }) => Promise<TotemState>;
  clearTotem: () => Promise<TotemState>;
  getDiscs: () => Promise<DiscState>;
  setDiscFromFile: (payload: {
    discId: string;
    filePath: string;
    title?: string;
    playback?: 'jukebox' | 'ears';
  }) => Promise<DiscState>;
  setDiscFromYoutube: (payload: {
    discId: string;
    url: string;
    playback?: 'jukebox' | 'ears';
  }) => Promise<DiscState>;
  setDiscPlayback: (payload: {
    discId: string;
    playback: 'jukebox' | 'ears';
  }) => Promise<DiscState>;
  setDiscVolume: (payload: { discId: string; volume: number }) => Promise<DiscState>;
  previewDisc: (payload: { discId: string }) => Promise<DiscState>;
  clearDisc: (payload: { discId: string }) => Promise<DiscState>;
  clearAllDiscs: () => Promise<DiscState>;
  checkModsForVersion: (payload: {
    items: Array<{ id: string; title?: string; kind?: string; filePath?: string; fileName?: string }>;
    mcVersion: string;
    loader?: string;
  }) => Promise<ModVersionCheck>;
  migrateModsToVersion: (payload: {
    mods: Array<ModVersionRow & { fromPath?: string }>;
    keepPaths?: string[];
  }) => Promise<{
    ok: boolean;
    updated: Array<{ id: string; filePath: string; fileName: string; version: string | null }>;
    failed: Array<{ id: string; title: string; message: string }>;
    message: string;
  }>;
  downloadLibraryMod: (payload: {
    id?: string;
    projectId?: string;
    mcVersion: string;
    loader?: string;
    kind?: 'mod' | 'resourcepack';
  }) => Promise<{
    ok: boolean;
    filePath?: string;
    fileName?: string;
    message?: string;
    partial?: boolean;
    missingDeps?: Array<{
      projectId?: string;
      title?: string;
      message?: string;
      requiredBy?: string;
    }>;
    files?: Array<{
      projectId?: string;
      title?: string;
      filePath?: string;
      fileName?: string;
      isDependency?: boolean;
    }>;
  }>;
  installMissingMods: (payload: {
    fixes?: Array<{ kind?: string; modId: string; version?: string; label?: string }>;
    modIds?: string[];
    mcVersion: string;
    loader?: string;
  }) => Promise<{
    ok: boolean;
    message?: string;
    installed?: Array<{
      modId: string;
      projectId?: string;
      title?: string;
      slug?: string;
      fileName?: string;
      filePath?: string;
      files?: Array<{
        projectId?: string;
        title?: string;
        filePath?: string;
        fileName?: string;
        isDependency?: boolean;
      }>;
    }>;
    failed?: Array<{ modId: string; title?: string; message?: string }>;
  }>;
  windowMinimize: () => Promise<{ ok: boolean }>;
  windowMaximizeToggle: () => Promise<{ ok: boolean; maximized?: boolean }>;
  windowClose: () => Promise<{ ok: boolean }>;
  windowIsMaximized: () => Promise<boolean>;
  onWindowState: (callback: (state: { maximized: boolean }) => void) => () => void;
  listGames?: () => Promise<RunningGame[]>;
  onGamesChanged?: (callback: (games: RunningGame[]) => void) => () => void;
  onGameState: (callback: (state: GameState) => void) => () => void;
  getAppUpdate?: () => Promise<AppUpdateState>;
  checkAppUpdate?: () => Promise<AppUpdateState>;
  restartToUpdate?: () => Promise<{ ok: boolean; message?: string }>;
  onAppUpdate?: (callback: (state: AppUpdateState) => void) => () => void;
  onSkinProfileUpdated: (
    callback: (
      payload: SkinProfileResult & {
        silent?: boolean;
        notices?: string[];
        addedCapes?: CapeInfo[];
        skinChanged?: boolean;
      },
    ) => void,
  ) => () => void;
  onGameLog: (callback: (entry: LogEntry | null) => void) => () => void;
  onJavaInstallProgress: (callback: (progress: JavaInstallProgress) => void) => () => void;
  onLaunchProgress: (callback: (progress: { percent: number; message?: string }) => void) => () => void;
  listRecordingSources: () => Promise<{
    ok: boolean;
    sources: Array<{ id: string; name: string; displayId?: string; thumbnailDataUrl?: string | null }>;
    message?: string;
  }>;
  getRecordingsDir: () => Promise<{ ok: boolean; path: string }>;
  openRecordingsFolder: () => Promise<{ ok: boolean; path: string }>;
  getRecordingSavePath: (payload?: { ext?: string }) => Promise<{ ok: boolean; path: string; dir?: string }>;
  writeRecordingFile: (payload: {
    path: string;
    data: ArrayBuffer | Uint8Array;
  }) => Promise<{ ok: boolean; path?: string; message?: string }>;
  setRecordingState: (payload: {
    recording?: boolean;
    source?: string;
  }) => Promise<{ ok: boolean; recording?: boolean }>;
  onRecordingCommand: (
    callback: (payload: { action: string; ts?: number }) => void,
  ) => () => void;
};

declare global {
  interface Window {
    xclient?: XClientAPI;
  }
}

