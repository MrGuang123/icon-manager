import { useEffect, useState, type MouseEvent, type PointerEvent } from "react";
import { managedAppSystemIcon, managedIconPreview } from "../catalog";
import type { RunningState } from "../hooks/useDockApps";
import type { AppEntry } from "../types/models";
import { ImageIcon } from "./Icons";

type CachedPreview = {
  src: string | null;
  missing: boolean;
  loaded: boolean;
};

const MAX_PREVIEW_CACHE_ENTRIES = 128;
const iconPreviewCache = new Map<string, CachedPreview>();

function previewKey(app: AppEntry): string {
  return `${app.id}\n${app.selectedIconId ?? ""}\n${app.appPath}\n${app.lastAppliedAt ?? ""}`;
}

function setCachedPreview(key: string, value: CachedPreview) {
  if (iconPreviewCache.has(key)) {
    iconPreviewCache.delete(key);
  }
  iconPreviewCache.set(key, value);
  while (iconPreviewCache.size > MAX_PREVIEW_CACHE_ENTRIES) {
    const oldest = iconPreviewCache.keys().next().value;
    if (oldest === undefined) break;
    iconPreviewCache.delete(oldest);
  }
}

export function pruneIconPreviewCache(apps: readonly AppEntry[]) {
  const activeKeys = new Set(apps.map(previewKey));
  for (const key of iconPreviewCache.keys()) {
    if (!activeKeys.has(key)) {
      iconPreviewCache.delete(key);
    }
  }
}

export function DockImage({
  app,
  iconWarning,
}: {
  app: AppEntry;
  iconWarning: (message: string) => void;
}) {
  const key = previewKey(app);
  const [preview, setPreview] = useState<CachedPreview>(
    () => iconPreviewCache.get(key) ?? { src: null, missing: false, loaded: false },
  );

  useEffect(() => {
    const cached = iconPreviewCache.get(key);
    if (cached) setPreview(cached);
    let active = true;
    const publish = (next: CachedPreview) => {
      setCachedPreview(key, next);
      if (active) {
        setPreview((current) => (
          current.src === next.src && current.missing === next.missing && current.loaded === next.loaded
            ? current
            : next
        ));
      }
    };
    void (async () => {
      let missing = false;
      if (app.selectedIconId) {
        try {
          const icon = await managedIconPreview(app.selectedIconId);
          publish({ src: icon.previewDataUrl, missing: false, loaded: true });
          return;
        } catch {
          missing = true;
        }
      }
      try {
        const src = await managedAppSystemIcon(app.id);
        publish({ src, missing, loaded: true });
      } catch {
        publish({ src: null, missing, loaded: true });
      }
    })();
    return () => { active = false; };
  }, [app.id, app.appPath, app.selectedIconId, app.lastAppliedAt, key]);

  return (
    <span className="dock-app-art">
      <span className="dock-frame">
        {preview.src
          ? <img src={preview.src} alt="" draggable={false} />
          : preview.loaded ? <ImageIcon className="dock-placeholder" /> : null}
      </span>
      {preview.missing && (
        <span
          className="dock-icon-warning"
          aria-hidden="true"
          onPointerEnter={() => iconWarning(`「${app.name}」的图标素材不可用，请重新导入。`)}
          title="图标素材不可用，请重新导入"
        >
          !
        </span>
      )}
    </span>
  );
}

type DockAppButtonProps = {
  app: AppEntry;
  status: RunningState;
  bouncing: boolean;
  onPointerDown: (event: PointerEvent<HTMLButtonElement>) => void;
  onPointerEnter?: () => void;
  onPointerLeave?: () => void;
  onContextMenu: (event: MouseEvent<HTMLButtonElement>) => void;
  onClick: (event: MouseEvent<HTMLButtonElement>) => void;
  onIconWarning: (message: string) => void;
};

export function DockAppButton({
  app,
  status,
  bouncing,
  onPointerDown,
  onPointerEnter,
  onPointerLeave,
  onContextMenu,
  onClick,
  onIconWarning,
}: DockAppButtonProps) {
  const statusLabel = status === "running"
    ? "运行中"
    : status === "unknown"
      ? "运行状态无法确定"
      : "未运行";

  return (
    <button
      type="button"
      className={bouncing ? "dock-app dock-app-bouncing" : "dock-app"}
      data-status={status}
      aria-label={`${app.name}，${statusLabel}`}
      onPointerDown={onPointerDown}
      onPointerEnter={onPointerEnter}
      onPointerLeave={onPointerLeave}
      onContextMenu={onContextMenu}
      onClick={onClick}
    >
      <DockImage app={app} iconWarning={onIconWarning} />
      <span className="dock-status" aria-hidden="true">{status === "unknown" ? "?" : ""}</span>
    </button>
  );
}
