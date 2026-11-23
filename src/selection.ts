import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

export type AppSelection = {
  path: string;
  name: string;
};

export type PngSelection = {
  path: string;
  fileName: string;
  sizeBytes: number;
  width: number;
  height: number;
  previewDataUrl: string;
};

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

export async function pickApp(): Promise<AppSelection | null> {
  // .app 是包，但在 macOS 文件面板里默认作为单个文件出现。
  // 这里用 .app 过滤器辅助选择；Rust 仍会检查包结构，过滤器不能作为安全边界。
  const selected = await open({
    title: "选择应用程序",
    multiple: false,
    directory: false,
    canCreateDirectories: false,
    defaultPath: "/Applications",
    filters: [{ name: "应用程序", extensions: ["app"] }],
  });

  const path = singlePath(selected);
  if (path === null) {
    return null;
  }

  return invoke<AppSelection>("inspect_app", { path });
}

export type IconApplyResult = {
  success: boolean;
  code: string;
  message: string;
};

export async function applyIcon(appPath: string, pngPath: string): Promise<IconApplyResult> {
  return invoke<IconApplyResult>("apply_icon", { appPath, pngPath });
}

export async function pickPng(): Promise<PngSelection | null> {
  const selected = await open({
    title: "选择 PNG 图标",
    multiple: false,
    directory: false,
    canCreateDirectories: false,
    filters: [{ name: "PNG 图片", extensions: ["png"] }],
  });

  const path = singlePath(selected);
  if (path === null) {
    return null;
  }

  return invoke<PngSelection>("inspect_png", { path });
}

function singlePath(selected: string | string[] | null): string | null {
  if (selected === null) {
    return null;
  }

  if (typeof selected !== "string") {
    throw {
      code: "UNKNOWN_ERROR",
      message: "请只选择一个文件。",
    } satisfies SelectionError;
  }

  return selected;
}
