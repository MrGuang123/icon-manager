import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type { AppEntry, SnippetEntry } from "./types/models";

export type SelectionError = {
  code: string;
  message: string;
};

export function readSelectionError(error: unknown): SelectionError {
  if (isSelectionError(error)) {
    return error;
  }

  if (typeof error === "string" && error.trim()) {
    try {
      const parsed: unknown = JSON.parse(error);
      if (isSelectionError(parsed)) {
        return parsed;
      }
    } catch {
      // The backend sometimes returns a plain message instead of JSON.
    }

    return { code: "UNKNOWN_ERROR", message: error };
  }

  return { code: "UNKNOWN_ERROR", message: "无法校验所选文件。" };
}

function isSelectionError(error: unknown): error is SelectionError {
  if (typeof error !== "object" || error === null) {
    return false;
  }

  const value = error as Record<string, unknown>;
  return typeof value.code === "string" && typeof value.message === "string";
}

export type AppMetadata = {
  path: string;
  name: string;
  bundleId: string | null;
};

export type IconDraft = {
  existingId?: string;
  sourcePath?: string;
  name: string;
};

export type IconPreview = {
  iconId: string;
  name: string;
  previewDataUrl: string;
};

export type FaithfulIconPreview = {
  iconId: string;
  name: string;
  previewDataUrl: string;
  contentRatio: number;
};

export type LargeIconPreview = {
  iconId: string;
  name: string;
  previewDataUrl: string;
  contentRatio: number;
  isOpaque: boolean;
  width: number;
  height: number;
};

export function listManagedApps(): Promise<AppEntry[]> {
  return invoke<AppEntry[]>("list_managed_apps");
}

export const FINDER_APP_PATH = "/System/Library/CoreServices/Finder.app";
export const FINDER_BUNDLE_ID = "com.apple.finder";

export function isFinderApp(app: {
  appPath?: string | null;
  path?: string | null;
  bundleId?: string | null;
}): boolean {
  const path = app.appPath ?? app.path ?? "";
  return app.bundleId === FINDER_BUNDLE_ID || path === FINDER_APP_PATH;
}

export function isSystemProtectedApp(app: {
  appPath?: string | null;
  path?: string | null;
  bundleId?: string | null;
}): boolean {
  const path = app.appPath ?? app.path ?? "";
  return isFinderApp(app) || path.startsWith("/System/");
}

export function describeManagedApp(path: string): Promise<AppMetadata> {
  return invoke<AppMetadata>("describe_managed_app", { path });
}

export function createManagedApp(appPath: string, icons: IconDraft[]): Promise<AppEntry> {
  return invoke<AppEntry>("create_managed_app", { appPath, icons });
}

export function updateManagedApp(id: string, appPath: string, icons: IconDraft[]): Promise<AppEntry> {
  return invoke<AppEntry>("update_managed_app", { id, appPath, icons });
}

export function deleteManagedApp(id: string): Promise<void> {
  return invoke<void>("delete_managed_app", { id });
}

export function managedIconPreview(iconId: string): Promise<IconPreview> {
  return invoke<IconPreview>("managed_icon_preview", { iconId });
}

export function managedIconFaithfulPreview(iconId: string): Promise<FaithfulIconPreview> {
  return invoke<FaithfulIconPreview>("managed_icon_faithful_preview", { iconId });
}

export function managedIconLargePreview(iconId: string): Promise<LargeIconPreview> {
  return invoke<LargeIconPreview>("managed_icon_large_preview", { iconId });
}

export function normalizeManagedIcon(
  appId: string,
  iconId: string,
  applySquircle: boolean,
): Promise<AppEntry> {
  return invoke<AppEntry>("normalize_managed_icon", { appId, iconId, applySquircle });
}

export function managedAppSystemIcon(appId: string, faithful = false): Promise<string> {
  return invoke<string>("managed_app_system_icon", { appId, faithful });
}

export function selectManagedIcon(appId: string, iconId: string): Promise<AppEntry> {
  return invoke<AppEntry>("select_managed_icon", { appId, iconId });
}

export function clearManagedIconSelection(appId: string): Promise<AppEntry> {
  return invoke<AppEntry>("clear_managed_icon_selection", { appId });
}

export function openNewFinderWindow(appId: string): Promise<void> {
  return invoke<void>("open_new_finder_window", { appId });
}

export function addManagedIcon(appId: string, sourcePath: string, name: string): Promise<AppEntry> {
  return invoke<AppEntry>("add_managed_icon", { appId, sourcePath, name });
}

export function renameManagedIcon(appId: string, iconId: string, name: string): Promise<AppEntry> {
  return invoke<AppEntry>("rename_managed_icon", { appId, iconId, name });
}

export function deleteManagedIcon(appId: string, iconId: string): Promise<AppEntry> {
  return invoke<AppEntry>("delete_managed_icon", { appId, iconId });
}

export function applyManagedIcon(appId: string): Promise<{ success: boolean; code: string; message: string }> {
  return invoke("apply_managed_icon", { appId });
}

export function restoreManagedIcon(appId: string): Promise<{ success: boolean; code: string; message: string }> {
  return invoke("restore_managed_icon", { appId });
}

export type BatchItemResult = {
  appId: string;
  appName: string;
  status: "success" | "failed" | "skipped" | string;
  code: string;
  message: string;
};

export type BatchApplyResult = {
  total: number;
  succeeded: number;
  failed: number;
  skipped: number;
  items: BatchItemResult[];
};

export type BatchProgress = {
  completed: number;
  total: number;
  appName: string;
  status: string;
};

export type AppVersionStatus = {
  appId: string;
  lastAppliedVersion: string;
  currentVersion: string | null;
  mayHaveUpdated: boolean;
};

export function applyAllManagedIcons(appIds?: string[]): Promise<BatchApplyResult> {
  return invoke<BatchApplyResult>("apply_all_managed_icons", appIds ? { appIds } : {});
}

export function checkManagedAppVersions(): Promise<AppVersionStatus[]> {
  return invoke<AppVersionStatus[]>("check_managed_app_versions");
}

export function dismissAppUpdateNotice(appId: string): Promise<AppEntry> {
  return invoke<AppEntry>("dismiss_app_update_notice", { appId });
}

export type BuiltinIconPreview = {
  name: string;
  format: string;
  previewDataUrl: string;
};

export function listBuiltinIcons(bundleId: string): Promise<BuiltinIconPreview[]> {
  return invoke<BuiltinIconPreview[]>("list_builtin_icons", { bundleId });
}

export type ManagedIcon = {
  path: string;
  previewDataUrl: string;
  name: string;
  width: number;
  height: number;
  lowResolution: boolean;
};

export const ICON_FILE_EXTENSIONS = [
  "png",
  "icns",
  "jpg",
  "jpeg",
  "webp",
  "heic",
  "heif",
  "tiff",
  "tif",
];

function trackFileDialog<T>(work: () => Promise<T>): Promise<T> {
  window.dispatchEvent(new CustomEvent("icon-manager-file-dialog", { detail: 1 }));
  return work().finally(() => {
    window.dispatchEvent(new CustomEvent("icon-manager-file-dialog", { detail: -1 }));
  });
}

export async function pickManagedApp(): Promise<AppMetadata | null> {
  return trackFileDialog(async () => {
    const selected = await open({
      title: "选择应用程序",
      multiple: false,
      directory: false,
      canCreateDirectories: false,
      defaultPath: "/Applications",
      filters: [{ name: "应用程序", extensions: ["app"] }],
    });
    if (typeof selected !== "string") {
      return null;
    }
    return describeManagedApp(selected);
  });
}

export function inspectManagedIcon(path: string): Promise<ManagedIcon> {
  return inspectIconPath(path);
}

async function inspectIconPath(path: string): Promise<ManagedIcon> {
  const inspected = await invoke<{
    fileName: string;
    previewDataUrl: string;
    width: number;
    height: number;
    lowResolution: boolean;
  }>("inspect_icon", {
    path,
  });
  return {
    path,
    previewDataUrl: inspected.previewDataUrl,
    name: iconNameFromFile(inspected.fileName),
    width: inspected.width,
    height: inspected.height,
    lowResolution: inspected.lowResolution,
  };
}

export async function pickManagedIcon(): Promise<ManagedIcon | null> {
  return trackFileDialog(async () => {
    const selected = await open({
      title: "选择图标",
      multiple: false,
      directory: false,
      canCreateDirectories: false,
      filters: [{ name: "图标", extensions: ICON_FILE_EXTENSIONS }],
    });
    if (typeof selected !== "string") {
      return null;
    }
    return inspectIconPath(selected);
  });
}

export async function pickManagedIcons(): Promise<ManagedIcon[]> {
  return trackFileDialog(async () => {
    const selected = await open({
      title: "选择图标",
      multiple: true,
      directory: false,
      canCreateDirectories: false,
      filters: [{ name: "图标", extensions: ICON_FILE_EXTENSIONS }],
    });
    if (selected === null) {
      return [];
    }
    const paths = Array.isArray(selected) ? selected : [selected];
    const inspected: ManagedIcon[] = [];
    for (const path of paths) {
      inspected.push(await inspectIconPath(path));
    }
    return inspected;
  });
}

export function iconNameFromFile(fileName: string): string {
  const stem = fileName.replace(/\.(png|icns|jpe?g|webp|heic|heif|tiff?)$/i, "").trim();
  return stem || "图标";
}

export function catalogError(error: unknown): SelectionError {
  return readSelectionError(error);
}

export function listSnippets(): Promise<SnippetEntry[]> {
  return invoke<SnippetEntry[]>("list_snippets");
}

export function createSnippet(title: string, content: string, tag: string | null): Promise<SnippetEntry> {
  return invoke<SnippetEntry>("create_snippet", { title, content, tag });
}

export function updateSnippet(
  id: string,
  title: string,
  content: string,
  tag: string | null,
): Promise<SnippetEntry> {
  return invoke<SnippetEntry>("update_snippet", { id, title, content, tag });
}

export function deleteSnippet(id: string): Promise<void> {
  return invoke<void>("delete_snippet", { id });
}
