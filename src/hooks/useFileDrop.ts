import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useEffect, useRef, useState } from "react";

export type DropKinds = {
  apps: number;
  pngs: number;
};

const NO_DROP: DropKinds = { apps: 0, pngs: 0 };

export function isAppPath(path: string): boolean {
  return path.replace(/\/+$/, "").toLowerCase().endsWith(".app");
}

const ICON_SUFFIXES = [
  ".png",
  ".icns",
  ".jpg",
  ".jpeg",
  ".webp",
  ".heic",
  ".heif",
  ".tiff",
  ".tif",
];

export function isIconPath(path: string): boolean {
  const lower = path.toLowerCase();
  return ICON_SUFFIXES.some((suffix) => lower.endsWith(suffix));
}

export function fileNameFromPath(path: string): string {
  return path.split("/").pop() ?? path;
}

export function classifyDroppedPaths(paths: string[]): DropKinds {
  return {
    apps: paths.filter(isAppPath).length,
    pngs: paths.filter(isIconPath).length,
  };
}

/**
 * Listens to Tauri's native drag-and-drop events.
 *
 * The listener is unavailable when the page is opened outside Tauri (for
 * example in a plain browser tab), in which case drag and drop is simply
 * disabled and the regular file pickers remain available.
 */
export function useFileDrop(onDrop: (paths: string[]) => void, enabled = true) {
  const [kinds, setKinds] = useState<DropKinds>(NO_DROP);
  const onDropRef = useRef(onDrop);

  useEffect(() => {
    onDropRef.current = onDrop;
  }, [onDrop]);

  useEffect(() => {
    if (!enabled) {
      setKinds(NO_DROP);
      return;
    }

    let cancelled = false;
    let unlisten: (() => void) | null = null;

    void (async () => {
      try {
        const stop = await getCurrentWebview().onDragDropEvent((event) => {
          if (cancelled) {
            return;
          }
          const payload = event.payload;
          if (payload.type === "enter") {
            setKinds(classifyDroppedPaths(payload.paths));
            return;
          }
          if (payload.type === "leave") {
            setKinds(NO_DROP);
            return;
          }
          if (payload.type === "drop") {
            setKinds(NO_DROP);
            if (payload.paths.length > 0) {
              onDropRef.current(payload.paths);
            }
          }
        });
        if (cancelled) {
          stop();
        } else {
          unlisten = stop;
        }
      } catch {
        // Not running inside a Tauri webview.
      }
    })();

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [enabled]);

  return {
    dragging: kinds.apps > 0 || kinds.pngs > 0,
    kinds,
  };
}
