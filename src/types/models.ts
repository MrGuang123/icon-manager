export type IconEntry = {
  id: string;
  name: string;
  storedFileName: string;
  createdAt: string;
};

export type AppEntry = {
  id: string;
  name: string;
  bundleId: string | null;
  appPath: string;
  isSelf: boolean;
  icons: IconEntry[];
  selectedIconId: string | null;
  lastAppliedIconId: string | null;
  lastAppliedAt: string | null;
  lastAppliedAppVersion?: string | null;
};

export type DockDisplayMode = "dock" | "ball";

export type DockRingStyle = "classic" | "starfield" | "astrolabe";

export type KeyOrbitTheme = "gold" | "jade" | "frost" | "crimson" | "aurora";

export type KeyOrbitFilterMode = "all" | "shortcutsAndFunction";

export type KeyOrbitFontSize = "small" | "medium" | "large";

export type KeyOrbitDuration = "short" | "medium" | "long";

export type KeyOrbitGlyphKind = "normal" | "modifier" | "action" | "combo" | "lock" | "ime";

export type KeyOrbitStatus = {
  enabled: boolean;
  permissionGranted: boolean;
  theme: KeyOrbitTheme;
  filterMode: KeyOrbitFilterMode;
  excludedBundleIds: string[];
  fontSize: KeyOrbitFontSize;
  duration: KeyOrbitDuration;
  combineShortcuts: boolean;
  combineRepeats: boolean;
};

export type EditorMode = "create" | "edit";

export type SnippetEntry = {
  id: string;
  title: string;
  content: string;
  tag: string | null;
  createdAt: string;
  updatedAt: string;
};
