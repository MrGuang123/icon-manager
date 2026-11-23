import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type PointerEvent } from "react";
import { catalogError, listManagedApps, managedAppSystemIcon, managedIconPreview } from "./catalog";
import { ImageIcon, SettingsIcon } from "./components/Icons";
import { iconScale, insertionIndex, placeOnRing, ringSlotIndex, scaleAroundRing } from "./dock-layout";
import { DockSettings, type DockSettingsHandle } from "./DockSettings";
import type { AppEntry, DockDisplayMode } from "./types/models";
import "./dock.css";

type RunningState = "running" | "notRunning" | "unknown";
type DockPosition = { centerX: number; bottomY: number };
type DockView = "dock" | "ball" | "settings" | "ring" | "ringSettings" | "ballSettings";
type Surface = { left: number; top: number; width: number; height: number };
type RingPoint = { x: number; y: number };
type DockLayout = {
  view: DockView;
  dock: Surface;
  panel: Surface | null;
  ring?: RingPoint[];
  center?: RingPoint | null;
  gear?: RingPoint | null;
};
type SortDrag = {
  pointerId: number;
  appId: string;
  x: number;
  y: number;
  originLeft: number;
  originTop: number;
  width: number;
  height: number;
  latestX: number;
  latestY: number;
  order: string[] | null;
  ringSlot: number | null;
};

const CENTER_ICON = 72;
const RING_ART = 64;
const GEAR_SIZE = 30;
const RING_MOTION_MS = 180;

const iconPreviewCache = new Map<string, { src: string | null; missing: boolean }>();

function previewKey(app: AppEntry): string {
  return `${app.id}\n${app.selectedIconId ?? ""}\n${app.appPath}\n${app.lastAppliedAt ?? ""}`;
}

function isRingView(view: string | undefined): boolean {
  return view === "ring" || view === "ringSettings";
}

function hideSurface() {
  const root = document.documentElement;
  root.style.transition = "none";
  root.style.opacity = "0";
}

function showSurface() {
  const root = document.documentElement;
  root.style.transition = "none";
  root.style.opacity = "1";
}

const SORT_THRESHOLD = 6;
const HOLD_MS = 500;
const INITIAL_LAYOUT: DockLayout = {
  view: "dock", dock: { left: 0, top: 0, width: 320, height: 124 }, panel: null, ring: [],
};
const CLICK_THRESHOLD = 6;

function writeScale(slot: HTMLElement, scale: number) {
  const next = (Math.round(scale * 100) / 100).toFixed(2);
  if (slot.style.getPropertyValue("--dock-scale") !== next) {
    slot.style.setProperty("--dock-scale", next);
  }
}

function paintScales(
  list: HTMLElement,
  pointerX: number | null,
  pointerY: number | null,
  draggedId: string | null,
) {
  const slots = [...list.querySelectorAll<HTMLElement>("[data-dock-id]")];
  const centerNode = pointerY === null ? null : list.querySelector(".dock-ring-center");
  const centerBounds = centerNode?.getBoundingClientRect();
  const center = centerBounds
    ? { x: centerBounds.left + centerBounds.width / 2, y: centerBounds.top + centerBounds.height / 2 }
    : null;
  const icons = slots.map((slot) => {
    const bounds = slot.getBoundingClientRect();
    return {
      slot,
      x: bounds.left + bounds.width / 2,
      y: bounds.top + bounds.height / 2,
    };
  });
  const outerRadius = center
    ? icons.reduce((max, icon) => Math.max(max, Math.hypot(icon.x - center.x, icon.y - center.y)), 0)
    : 0;
  const pointerFromCenter = center && pointerX !== null && pointerY !== null
    ? Math.hypot(pointerX - center.x, pointerY - center.y)
    : null;
  for (const icon of icons) {
    const id = icon.slot.dataset.dockId ?? "";
    if (pointerX === null || id === draggedId) {
      writeScale(icon.slot, 1);
      continue;
    }
    const distance = pointerY === null
      ? Math.abs(pointerX - icon.x)
      : Math.hypot(pointerX - icon.x, pointerY - icon.y);
    writeScale(
      icon.slot,
      pointerFromCenter === null ? iconScale(distance) : scaleAroundRing(pointerFromCenter, distance, outerRadius),
    );
  }
}

function useDockApps() {
  const [apps, setApps] = useState<AppEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [running, setRunning] = useState<Record<string, RunningState>>({});

  const catalogRequest = useRef(0);
  const runningRequest = useRef(0);
  const refreshRunning = useCallback(async () => {
    const request = ++runningRequest.current;
    try {
      const statuses = await invoke<{ appId: string; status: RunningState }[]>("dock_running_apps");
      if (request === runningRequest.current) {
        setRunning(Object.fromEntries(statuses.map(({ appId, status }) => [appId, status])));
      }
    } catch {
      if (request === runningRequest.current) setRunning({});
    }
  }, []);
  const reload = useCallback(async () => {
    const request = ++catalogRequest.current;
    try {
      const next = await listManagedApps();
      if (request !== catalogRequest.current) return;
      setApps(next);
      setLoadError(null);
    } catch (error) {
      if (request === catalogRequest.current) setLoadError(catalogError(error).message);
    } finally {
      if (request === catalogRequest.current) {
        setLoading(false);
        void refreshRunning();
      }
    }
  }, [refreshRunning]);

  useEffect(() => {
    let active = true;
    const subscription = listen("dock-running-changed", () => { if (active) void refreshRunning(); });
    void subscription.catch(() => {}).then(() => {
      if (active) void reload();
    });
    return () => {
      active = false;
      catalogRequest.current += 1;
      runningRequest.current += 1;
      void subscription.then((unlisten) => unlisten()).catch(() => {});
    };
  }, [reload, refreshRunning]);

  return { apps, setApps, loading, loadError, running, reload };
}

function DockImage({ app, iconWarning }: { app: AppEntry; iconWarning: (message: string) => void }) {
  const key = previewKey(app);
  const [preview, setPreview] = useState<{ src: string | null; missing: boolean }>(
    () => iconPreviewCache.get(key) ?? { src: null, missing: false },
  );

  useEffect(() => {
    const cached = iconPreviewCache.get(key);
    if (cached) setPreview(cached);
    let active = true;
    const publish = (next: { src: string | null; missing: boolean }) => {
      iconPreviewCache.set(key, next);
      if (active) setPreview((current) => (
        current.src === next.src && current.missing === next.missing ? current : next
      ));
    };
    void (async () => {
      let missing = false;
      if (app.selectedIconId) {
        try {
          const icon = await managedIconPreview(app.selectedIconId);
          publish({ src: icon.previewDataUrl, missing: false });
          return;
        } catch {
          missing = true;
        }
      }
      try {
        const src = await managedAppSystemIcon(app.id);
        publish({ src, missing });
      } catch {
        publish({ src: null, missing });
      }
    })();
    return () => { active = false; };
  }, [app.id, app.appPath, app.selectedIconId, app.lastAppliedAt, key]);

  return (
    <span className="dock-app-art">
      <span className="dock-app-icon">
        {preview.src
          ? <img src={preview.src} alt="" draggable={false} />
          : preview.missing ? <ImageIcon className="dock-placeholder" /> : null}
      </span>
      {preview.missing && (
        <span className="dock-icon-warning" aria-hidden="true"
          onPointerEnter={() => iconWarning(`「${app.name}」的图标素材不可用，请重新导入。`)}
          title="图标素材不可用，请重新导入">!</span>
      )}
    </span>
  );
}

function YinYangMark() {
  return (
    <svg className="yin-yang-mark" viewBox="0 0 100 100" aria-hidden="true">
      <circle cx="50" cy="50" r="50" fill="#f4f0e6" />
      <path fill="#1b1b1b" d="M50 0a50 50 0 1 0 0 100 25 25 0 1 0 0-50 25 25 0 1 1 0-50" />
      <circle cx="50" cy="25" r="8" fill="#1b1b1b" />
      <circle cx="50" cy="75" r="8" fill="#f4f0e6" />
    </svg>
  );
}

function YinYangBall() {
  return (
    <span className="yin-yang">
      <span className="yin-yang-spin">
        <YinYangMark />
      </span>
      <span className="yin-yang-light" />
    </span>
  );
}

function GearButton({ expanded, onClick, style }: {
  expanded: boolean;
  onClick: () => void;
  style?: CSSProperties;
}) {
  return (
    <button
      className="dock-gear-badge"
      type="button"
      style={style}
      aria-label="设置"
      title="设置"
      aria-expanded={expanded}
      aria-controls={expanded ? "dock-settings-panel" : undefined}
      onPointerDown={(event) => event.stopPropagation()}
      onClick={(event) => {
        event.stopPropagation();
        onClick();
      }}
    >
      <SettingsIcon />
    </button>
  );
}

export function Dock() {
  const { apps, setApps, loading, loadError, running, reload } = useDockApps();
  const [mode, setMode] = useState<DockDisplayMode | null>(null);
  const [layout, setLayout] = useState<DockLayout | null>(null);
  const [ballExpanded, setBallExpanded] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [windowMoving, setWindowMoving] = useState(false);
  const settings = useRef<DockSettingsHandle>(null);
  const collapseTimer = useRef<number | undefined>(undefined);
  const collapseAttempt = useRef(0);
  const listRef = useRef<HTMLDivElement>(null);
  const ringRef = useRef<HTMLElement>(null);
  const drag = useRef<SortDrag | null>(null);
  const suppressClick = useRef(false);
  const saving = useRef(false);
  const moving = useRef(false);
  const moveTimer = useRef<number | undefined>(undefined);
  const opening = useRef(new Set<string>());
  const holdTimer = useRef<number | undefined>(undefined);
  const optionDown = useRef(false);
  const runningRef = useRef(running);
  const ghostRef = useRef<HTMLDivElement>(null);
  const layoutRef = useRef<DockLayout | null>(null);
  const ringOpen = useRef(false);
  const settingsRef = useRef(false);
  const menuRef = useRef(false);
  const dialogHold = useRef(0);
  const ballDrag = useRef<{ pointerId: number; x: number; y: number; moved: boolean } | null>(null);
  const [dragOrder, setDragOrder] = useState<string[] | null>(null);
  const [draggedId, setDraggedId] = useState<string | null>(null);
  const [bouncingId, setBouncingId] = useState<string | null>(null);
  const [menu, setMenu] = useState<{ appId: string; x: number; y: number; force: boolean } | null>(null);
  const [menuHover, setMenuHover] = useState(false);
  const [menuPressed, setMenuPressed] = useState(false);
  const [feedback, setFeedback] = useState<string | null>(null);
  const [ringMotion, setRingMotion] = useState<"in" | "out" | null>(null);
  const ringMotionRef = useRef<"in" | "out" | null>(null);
  const collapseRingRef = useRef<() => void>(() => {});
  const revealRef = useRef(false);
  runningRef.current = running;

  useEffect(() => () => {
    window.clearTimeout(moveTimer.current);
    window.clearTimeout(holdTimer.current);
  }, []);

  useEffect(() => {
    const trackOption = (event: KeyboardEvent) => {
      optionDown.current = event.altKey;
      if (event.key === "Escape") {
        const menuWasOpen = menuRef.current;
        setMenu(null);
        if (!menuWasOpen && ringOpen.current && !settingsRef.current && dialogHold.current === 0 && !drag.current?.order) {
          collapseRingRef.current();
        }
        return;
      }
      setMenu((current) => (current ? { ...current, force: event.altKey } : current));
    };
    const dismissMenu = (event: globalThis.PointerEvent) => {
      if (event.target instanceof Element && event.target.closest(".dock-menu")) return;
      setMenu(null);
    };
    window.addEventListener("keydown", trackOption);
    window.addEventListener("keyup", trackOption);
    const clearScales = () => {
      if (!drag.current?.order && listRef.current) paintScales(listRef.current, null, null, null);
    };
    const onFileDialog = (event: Event) => {
      const detail = (event as CustomEvent<number>).detail;
      dialogHold.current = Math.max(0, dialogHold.current + detail);
    };
    const onBlur = () => {
      if (ringOpen.current && !settingsRef.current && dialogHold.current === 0 && !drag.current?.order && !moving.current) {
        collapseRingRef.current();
        setMenu(null);
      }
    };
    const leftWindow = (event: MouseEvent) => {
      if (event.relatedTarget === null) clearScales();
    };
    window.addEventListener("pointerdown", dismissMenu);
    window.addEventListener("blur", clearScales);
    window.addEventListener("blur", onBlur);
    document.addEventListener("mouseout", leftWindow);
    window.addEventListener("icon-manager-file-dialog", onFileDialog);
    return () => {
      window.removeEventListener("keydown", trackOption);
      window.removeEventListener("keyup", trackOption);
      window.removeEventListener("pointerdown", dismissMenu);
      window.removeEventListener("blur", clearScales);
      window.removeEventListener("blur", onBlur);
      document.removeEventListener("mouseout", leftWindow);
      window.removeEventListener("icon-manager-file-dialog", onFileDialog);
    };
  }, []);

  useEffect(() => {
    let active = true;
    void invoke<DockDisplayMode>("get_dock_display_mode").then(
      (saved) => { if (active) setMode(saved); },
      (error) => {
        if (active) {
          setMode("dock");
          setFeedback(catalogError(error).message);
        }
      },
    );
    const subscription = listen<DockLayout>("dock-layout-changed", ({ payload }) => {
      if (active) setLayout((current) => !current || current.view === payload.view ? payload : current);
    });
    void subscription.catch(() => {});
    return () => {
      active = false;
      void subscription.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);

  const showRing = mode === "ball" && ballExpanded;
  ringOpen.current = showRing;
  settingsRef.current = settingsOpen;
  menuRef.current = menu !== null;
  layoutRef.current = layout;
  const view: DockView = settingsOpen && showRing
    ? "ringSettings"
    : settingsOpen && mode === "ball"
      ? "ballSettings"
      : settingsOpen
        ? "settings"
        : showRing
          ? "ring"
          : mode === "ball"
            ? "ball"
            : "dock";
  useEffect(() => {
    if (mode === null || windowMoving) return;
    const previous = layoutRef.current;
    const cross = previous != null && isRingView(previous.view) !== isRingView(view);
    if (cross) hideSurface();
    let active = true;
    void invoke<DockLayout>("fit_dock_window", { view }).then(
      (next) => {
        if (!active) return;
        if (cross) revealRef.current = true;
        if (cross && isRingView(view) && !window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
          ringMotionRef.current = "in";
          setRingMotion("in");
          window.setTimeout(() => {
            if (ringMotionRef.current === "in") {
              ringMotionRef.current = null;
              setRingMotion(null);
            }
          }, RING_MOTION_MS);
        }
        setLayout(next);
      },
      (error) => {
        if (cross) showSurface();
        if (active) {
          setLayout((current) => current ?? INITIAL_LAYOUT);
          setFeedback(catalogError(error).message);
        }
      },
    );
    return () => { active = false; };
  }, [view, mode, apps.length, windowMoving]);

  useLayoutEffect(() => {
    if (!revealRef.current) return;
    revealRef.current = false;
    showSurface();
  });

  const cancelCollapse = useCallback(() => {
    window.clearTimeout(collapseTimer.current);
    collapseAttempt.current += 1;
  }, []);

  const scheduleCollapse = useCallback(() => {
    // The ring stays open until the center icon, Esc, or another app is chosen.
    cancelCollapse();
  }, [cancelCollapse]);

  useEffect(() => {
    scheduleCollapse();
    return cancelCollapse;
  }, [scheduleCollapse, cancelCollapse, layout?.view]);

  function moveWindow(event: PointerEvent<HTMLDivElement>) {
    if (event.button !== 0 || moving.current) return;
    moving.current = true;
    cancelCollapse();
    setWindowMoving(true);
    setFeedback(null);
    void (async () => {
      try {
        const start = await invoke<DockPosition>("begin_dock_drag");
        const checkRelease = async () => {
          try {
            if (await invoke<boolean>("finish_dock_drag", { start })) {
              moving.current = false;
              setWindowMoving(false);
            } else moveTimer.current = window.setTimeout(() => void checkRelease(), 120);
          } catch (error) {
            moving.current = false;
            setWindowMoving(false);
            setFeedback(catalogError(error).message);
          }
        };
        moveTimer.current = window.setTimeout(() => void checkRelease(), 150);
      } catch (error) {
        moving.current = false;
        setWindowMoving(false);
        setFeedback(catalogError(error).message);
      }
    })();
  }

  function placeGhost(clientX: number, clientY: number) {
    const current = drag.current;
    if (!current) return;
    current.latestX = clientX;
    current.latestY = clientY;
    const node = ghostRef.current;
    if (!node) return;
    node.style.left = `${current.originLeft + clientX - current.x}px`;
    node.style.top = `${current.originTop + clientY - current.y}px`;
    node.style.width = `${current.width}px`;
    node.style.height = `${current.height}px`;
  }

  function showQuitMenu(appId: string, x: number, y: number, force: boolean) {
    suppressClick.current = true;
    if (runningRef.current[appId] !== "running") {
      setMenu(null);
      return;
    }
    setMenuHover(false);
    setMenuPressed(false);
    setMenu({ appId, x, y, force });
  }

  function startSort(event: PointerEvent<HTMLButtonElement>, appId: string) {
    if (event.button !== 0 || !event.isPrimary || event.ctrlKey || event.metaKey || saving.current) return;
    suppressClick.current = false;
    const art = event.currentTarget.querySelector(".dock-app-art");
    const bounds = art?.getBoundingClientRect();
    drag.current = {
      pointerId: event.pointerId,
      appId,
      x: event.clientX,
      y: event.clientY,
      originLeft: bounds?.left ?? event.clientX,
      originTop: bounds?.top ?? event.clientY,
      width: bounds?.width ?? 39,
      height: bounds?.height ?? 39,
      latestX: event.clientX,
      latestY: event.clientY,
      order: null,
      ringSlot: null,
    };
    window.clearTimeout(holdTimer.current);
    holdTimer.current = window.setTimeout(() => {
      const current = drag.current;
      if (!current || current.order || current.appId !== appId) return;
      drag.current = null;
      showQuitMenu(appId, current.x, current.y, event.altKey || optionDown.current);
    }, HOLD_MS);
  }

  function moveSort(event: PointerEvent<HTMLElement>) {
    const current = drag.current;
    const list = (ringOpen.current ? ringRef.current : listRef.current) ?? listRef.current;
    if (!current || event.pointerId !== current.pointerId || !list) return;
    if (!current.order) {
      if (Math.hypot(event.clientX - current.x, event.clientY - current.y) < SORT_THRESHOLD) return;
      window.clearTimeout(holdTimer.current);
      list.setPointerCapture(event.pointerId);
      suppressClick.current = true;
      cancelCollapse();
      setMenu(null);
      const index = apps.findIndex((app) => app.id === current.appId);
      current.ringSlot = index >= 0 ? index : null;
      placeGhost(event.clientX, event.clientY);
      setDraggedId(current.appId);
    }
    placeGhost(event.clientX, event.clientY);
    const ringLayout = layoutRef.current;
    if (ringOpen.current && ringLayout?.center && apps.length > 0) {
      const host = list.getBoundingClientRect();
      const ids = apps.map((app) => app.id);
      const slot = ringSlotIndex(ids.length, ringLayout.center, {
        x: event.clientX - host.left,
        y: event.clientY - host.top,
      }, current.ringSlot);
      current.ringSlot = slot;
      const order = placeOnRing(ids, current.appId, slot);
      if (current.order?.every((id, index) => id === order[index]) && current.order.length === order.length) return;
      current.order = order;
      setDragOrder(order);
      return;
    }
    const slots = Array.from(list.querySelectorAll<HTMLElement>("[data-dock-id]"))
      .filter((slot) => slot.dataset.dockId !== current.appId);
    const index = insertionIndex(slots.map((slot) => {
      const bounds = slot.getBoundingClientRect();
      return bounds.left + bounds.width / 2;
    }), event.clientX);
    const order = slots.map((slot) => slot.dataset.dockId ?? "");
    order.splice(index === -1 ? order.length : index, 0, current.appId);
    if (current.order?.every((id, i) => id === order[i]) && current.order.length === order.length) return;
    current.order = order;
    setDragOrder(order);
  }

  function finishSort(event: PointerEvent<HTMLElement>, cancelled = false) {
    const current = drag.current;
    if (!current || event.pointerId !== current.pointerId) return;
    window.clearTimeout(holdTimer.current);
    drag.current = null;
    setDraggedId(null);
    const list = (ringOpen.current ? ringRef.current : listRef.current) ?? listRef.current;
    const bounds = list?.getBoundingClientRect();
    const inside = bounds && event.clientX >= bounds.left && event.clientX <= bounds.right
      && event.clientY >= bounds.top && event.clientY <= bounds.bottom;
    if (list) paintScales(list, inside ? event.clientX : null, ringOpen.current && inside ? event.clientY : null, null);
    if (cancelled || !inside || !current.order || current.order.every((id, i) => id === apps[i]?.id)) {
      setDragOrder(null);
      return;
    }
    saving.current = true;
    setFeedback(null);
    void invoke<AppEntry[]>("reorder_managed_apps", { appIds: current.order }).then(
      (saved) => setApps(saved),
      (error) => setFeedback(catalogError(error).message),
    ).finally(() => {
      setDragOrder(null);
      saving.current = false;
    });
  }

  function openApp(appId: string) {
    if (opening.current.has(appId)) return;
    const shouldBounce = runningRef.current[appId] === "notRunning";
    opening.current.add(appId);
    if (shouldBounce) setBouncingId(appId);
    setFeedback(null);
    void invoke("launch_dock_app", { appId }).catch((error: unknown) => {
      setFeedback(catalogError(error).message);
    }).finally(() => {
      opening.current.delete(appId);
      setBouncingId((current) => (current === appId ? null : current));
    });
  }

  function quitApp(appId: string, force: boolean) {
    setMenu(null);
    setFeedback(null);
    void invoke("quit_dock_app", { appId, force }).catch((error: unknown) => {
      setFeedback(catalogError(error).message);
    });
  }

  function collapseRing() {
    if (!ringOpen.current || ringMotionRef.current === "out") return;
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      setBallExpanded(false);
      return;
    }
    ringMotionRef.current = "out";
    setRingMotion("out");
    window.setTimeout(() => {
      hideSurface();
      ringMotionRef.current = null;
      setRingMotion(null);
      setBallExpanded(false);
    }, RING_MOTION_MS);
  }
  collapseRingRef.current = collapseRing;

  function openManagement() {
    cancelCollapse();
    if (settingsOpen) {
      if (settings.current) settings.current.requestClose();
      else setSettingsOpen(false);
    } else {
      setFeedback(null);
      setSettingsOpen(true);
    }
  }

  const draggedApp = draggedId ? apps.find((app) => app.id === draggedId) ?? null : null;
  useLayoutEffect(() => {
    if (!draggedApp) return;
    if (drag.current) placeGhost(drag.current.latestX, drag.current.latestY);
  }, [draggedApp]);

  const byId = new Map(apps.map((app) => [app.id, app]));
  const visibleApps = dragOrder ? dragOrder.flatMap((id) => {
    const app = byId.get(id);
    return app ? [app] : [];
  }) : apps;
  const message = loadError ?? feedback;

  if (mode === null || !layout) return null;
  const ringOnScreen = mode === "ball"
    && (layout.view === "ring" || layout.view === "ringSettings")
    && layout.center != null
    && layout.gear != null;

  return (
    <>
    {mode === "ball" && !ringOnScreen && (
      <div className="dock-ball-wrap" style={layout.dock}>
      <button type="button" className="dock-ball"
        aria-label="展开 Icon Manager 程序坞" title={message ?? "展开程序坞"}
        onPointerDown={(event) => {
          if (event.button !== 0) return;
          ballDrag.current = { pointerId: event.pointerId, x: event.clientX, y: event.clientY, moved: false };
          event.currentTarget.setPointerCapture(event.pointerId);
        }}
        onPointerMove={(event) => {
          const current = ballDrag.current;
          if (!current || current.pointerId !== event.pointerId || current.moved) return;
          if (Math.hypot(event.clientX - current.x, event.clientY - current.y) < CLICK_THRESHOLD) return;
          current.moved = true;
          if (event.currentTarget.hasPointerCapture(event.pointerId)) {
            event.currentTarget.releasePointerCapture(event.pointerId);
          }
          moving.current = true;
          setWindowMoving(true);
          void (async () => {
            try {
              const start = await invoke<DockPosition>("begin_dock_drag");
              const checkRelease = async () => {
                try {
                  if (await invoke<boolean>("finish_dock_drag", { start })) {
                    moving.current = false;
                    setWindowMoving(false);
                  } else {
                    window.setTimeout(() => void checkRelease(), 120);
                  }
                } catch (error) {
                  moving.current = false;
                  setWindowMoving(false);
                  setFeedback(catalogError(error).message);
                }
              };
              window.setTimeout(() => void checkRelease(), 150);
            } catch (error) {
              moving.current = false;
              setWindowMoving(false);
              setFeedback(catalogError(error).message);
            }
          })();
        }}
        onPointerUp={(event) => {
          const current = ballDrag.current;
          if (!current || current.pointerId !== event.pointerId) return;
          ballDrag.current = null;
          if (!current.moved) {
            setFeedback(null);
            setBallExpanded(true);
          }
        }}>
        <YinYangBall />
      </button>
      <GearButton expanded={settingsOpen} onClick={openManagement} />
      </div>
    )}
    {ringOnScreen && layout.center && layout.gear && (
      <section
        ref={ringRef}
        className={ringMotion === "in" ? "dock-ring is-opening" : ringMotion === "out" ? "dock-ring is-closing" : "dock-ring"}
        style={layout.dock}
        aria-label="Icon Manager 程序坞"
        onPointerMove={(event) => {
          moveSort(event);
          if (ringRef.current) {
            paintScales(ringRef.current, event.clientX, event.clientY, drag.current?.order ? drag.current.appId : null);
          }
        }}
        onPointerUp={(event) => finishSort(event)}
        onPointerCancel={(event) => finishSort(event, true)}
        onLostPointerCapture={(event) => finishSort(event, true)}
      >
        <button
          type="button"
          className="dock-ring-center"
          style={{ left: layout.center.x - CENTER_ICON / 2, top: layout.center.y - CENTER_ICON / 2 }}
          aria-label="收起程序坞"
          title="收起"
          onClick={() => {
            if (drag.current?.order) return;
            if (settingsOpen && settings.current) {
              settings.current.requestClose();
              return;
            }
            collapseRing();
          }}
        >
          <YinYangBall />
        </button>
        {(dragOrder ?? apps.map((app) => app.id)).map((id, index) => {
          const app = apps.find((item) => item.id === id);
          const point = layout.ring?.[index];
          if (!app || !point) return null;
          const status = running[app.id] ?? "unknown";
          const statusLabel = status === "running" ? "运行中" : status === "unknown" ? "运行状态无法确定" : "未运行";
          const dragging = draggedId === app.id;
          return (
            <div
              key={app.id}
              className={dragging ? "dock-ring-slot dock-slot-gap" : "dock-ring-slot"}
              data-dock-id={app.id}
              style={{ left: point.x - RING_ART / 2, top: point.y - RING_ART / 2 }}
            >
              {!dragging && (
                <button
                  type="button"
                  className={bouncingId === app.id ? "dock-app dock-app-bouncing" : "dock-app"}
                  data-status={status}
                  aria-label={`${app.name}，${statusLabel}`}
                  title={`${app.name} · ${statusLabel}`}
                  onPointerDown={(event) => startSort(event, app.id)}
                  onContextMenu={(event) => {
                    event.preventDefault();
                    window.clearTimeout(holdTimer.current);
                    drag.current = null;
                    showQuitMenu(app.id, event.clientX, event.clientY, event.altKey || optionDown.current);
                  }}
                  onClick={(event) => {
                    if (event.detail !== 0 && suppressClick.current) {
                      suppressClick.current = false;
                      return;
                    }
                    if (event.metaKey || event.ctrlKey || saving.current) return;
                    openApp(app.id);
                  }}
                >
                  <DockImage app={app} iconWarning={setFeedback} />
                  <span className="dock-status" aria-hidden="true">{status === "unknown" ? "?" : ""}</span>
                </button>
              )}
            </div>
          );
        })}
        <GearButton
          expanded={settingsOpen}
          onClick={openManagement}
          style={{ left: layout.gear.x - GEAR_SIZE / 2, top: layout.gear.y - GEAR_SIZE / 2 }}
        />
      </section>
    )}
    <section className="dock" hidden={mode === "ball" || showRing} style={layout.dock} aria-label="Icon Manager 程序坞"
      onPointerEnter={cancelCollapse}
      onPointerLeave={() => {
        if (!drag.current?.order && listRef.current) paintScales(listRef.current, null, null, null);
        scheduleCollapse();
      }}>
      <div className="dock-message-area">
        {message && <div className="dock-message" role="status" title={message}>{message}</div>}
      </div>
      <div className="dock-tray" onPointerDown={(event) => {
        if (event.target === event.currentTarget) moveWindow(event);
      }}>
        <div className="dock-grip" title="拖动程序坞" onPointerDown={moveWindow} aria-hidden="true">
          <span />
        </div>
        <div
          ref={listRef} className="dock-items" aria-label="已管理应用"
          onPointerDown={(event) => {
            if (event.target === event.currentTarget) moveWindow(event);
          }}
          onPointerMove={(event) => {
            moveSort(event);
            if (listRef.current) {
              paintScales(
                listRef.current,
                event.clientX,
                ringOpen.current ? event.clientY : null,
                drag.current?.order ? drag.current.appId : null,
              );
            }
          }}
          onPointerUp={(event) => finishSort(event)}
          onPointerCancel={(event) => finishSort(event, true)}
          onLostPointerCapture={(event) => finishSort(event, true)}
          onPointerLeave={(event) => {
            if (!drag.current?.order && listRef.current) paintScales(listRef.current, null, null, null);
            if (!drag.current?.order) finishSort(event, true);
          }}
        >
          {visibleApps.length === 0 && (
            <span className="dock-empty">{loading ? "正在读取应用…" : loadError ? "应用列表不可用" : "还没有添加应用"}</span>
          )}
          {visibleApps.map((app) => {
            const status = running[app.id] ?? "unknown";
            const statusLabel = status === "running" ? "运行中" : status === "unknown" ? "运行状态无法确定" : "未运行";
            const dragging = draggedId === app.id;
            return (
              <div key={app.id} className={dragging ? "dock-slot dock-slot-gap" : "dock-slot"} data-dock-id={app.id}>
                {!dragging && (
                  <button
                    type="button"
                    className={bouncingId === app.id ? "dock-app dock-app-bouncing" : "dock-app"}
                    data-status={status}
                    aria-label={`${app.name}，${statusLabel}`}
                    title={`${app.name} · ${statusLabel}`}
                    onPointerDown={(event) => startSort(event, app.id)}
                    onContextMenu={(event) => {
                      event.preventDefault();
                      window.clearTimeout(holdTimer.current);
                      drag.current = null;
                      showQuitMenu(app.id, event.clientX, event.clientY, event.altKey || optionDown.current);
                    }}
                    onClick={(event) => {
                      // Pointer-up after a reorder or menu still produces a click on the button.
                      if (event.detail !== 0 && suppressClick.current) {
                        suppressClick.current = false;
                        return;
                      }
                      if (event.metaKey || event.ctrlKey || saving.current) return;
                      openApp(app.id);
                    }}
                  >
                    <DockImage app={app} iconWarning={setFeedback} />
                    <span className="dock-status" aria-hidden="true">{status === "unknown" ? "?" : ""}</span>
                  </button>
                )}
              </div>
            );
          })}
        </div>
        <button className="dock-settings" type="button" aria-label="设置" title="设置"
          aria-expanded={settingsOpen} aria-controls={settingsOpen ? "dock-settings-panel" : undefined} onClick={openManagement}>
          <SettingsIcon />
        </button>
      </div>
    </section>
    {draggedApp && (
      <div
        ref={ghostRef}
        className={showRing ? "dock-ghost dock-ghost-ring" : "dock-ghost"}
        style={drag.current ? {
          left: drag.current.originLeft + drag.current.latestX - drag.current.x,
          top: drag.current.originTop + drag.current.latestY - drag.current.y,
          width: drag.current.width,
          height: drag.current.height,
        } : undefined}
      >
        <DockImage app={draggedApp} iconWarning={setFeedback} />
      </div>
    )}
    {menu && (
      <div className="dock-menu" role="menu" style={{ left: menu.x, top: menu.y }}>
        <button
          type="button"
          role="menuitem"
          className={menuPressed ? "is-pressed" : menuHover ? "is-hover" : undefined}
          onPointerEnter={() => setMenuHover(true)}
          onPointerLeave={() => {
            setMenuHover(false);
            setMenuPressed(false);
          }}
          onPointerDown={() => setMenuPressed(true)}
          onPointerUp={() => setMenuPressed(false)}
          onClick={() => quitApp(menu.appId, menu.force)}
        >
          {menu.force ? "强制退出" : "退出"}
        </button>
      </div>
    )}
    {settingsOpen && layout.panel && (
      <DockSettings ref={settings} style={layout.panel} apps={apps} loading={loading} loadError={loadError}
        reload={reload} mode={mode} onModeChanged={setMode} onClose={() => setSettingsOpen(false)} />
    )}
    </>
  );
}
