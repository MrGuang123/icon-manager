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
  icons: IconEntry[];
  selectedIconId: string | null;
  lastAppliedIconId: string | null;
  lastAppliedAt: string | null;
};

export type DockDisplayMode = "dock" | "ball";

export type IconConfig = {
  schemaVersion: 3;
  apps: AppEntry[];
  dockPosition: { centerX: number; bottomY: number } | null;
  dockDisplayMode: DockDisplayMode;
};

export type EditorMode = "create" | "edit";

export type OperationResult = {
  success: boolean;
  code: string;
  message: string;
};
