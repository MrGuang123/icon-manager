import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useReducer,
  useRef,
  useState,
  type CSSProperties,
  type MouseEvent,
} from "react";
import { catalogError, isFinderApp, openNewFinderWindow } from "./catalog";
import { DockAppButton, DockImage, pruneIconPreviewCache } from "./components/DockAppButton";
import { DockMenu, type DockMenuState } from "./components/DockMenu";
import { SettingsIcon } from "./components/Icons";
import { RingStarfield } from "./components/RingStarfield";
import { YinYangBall } from "./components/YinYangBall";
import {
  DEFAULT_DOCK_METRICS,
  isRingView,
  type DockLayout,
  type DockMetrics,
  type DockView,
} from "./dock-layout";
import { DockSettings, type DockSettingsHandle, type SettingsTab } from "./DockSettings";
import { useDockApps } from "./hooks/useDockApps";
import { useFocusTimer } from "./hooks/useFocusTimer";
import { paintScales, useSortDrag } from "./hooks/useSortDrag";
import { useWindowDrag } from "./hooks/useWindowDrag";
import type { DockDisplayMode, DockRingStyle, KeyOrbitStatus } from "./types/models";
import { EYE_CARE_REMINDER } from "./utils/focusTimer";
import "./dock.css";

const RING_CLASSIC_OPEN_MS = 200;
const RING_CLASSIC_CLOSE_MS = 170;
const RING_COSMIC_OPEN_MS = 240;
const RING_COSMIC_CLOSE_MS = 190;
const RING_MOTION_FALLBACK_PAD_MS = 140;
const BOUNCE_TIMEOUT_MS = 8000;
const TOAST_VISIBLE_MS = 4500;
const TOAST_FADE_MS = 300;
const HOVER_LABEL_MS = 300;

const INITIAL_LAYOUT: DockLayout = {
  view: "dock",
  dock: { left: 0, top: 0, width: 320, height: DEFAULT_DOCK_METRICS.dockHeight },
  panel: null,
  ring: [],
  metrics: DEFAULT_DOCK_METRICS,
};

function applyDockMetrics(metrics: DockMetrics) {
  const root = document.documentElement.style;
  root.setProperty("--dock-height", `${metrics.dockHeight}px`);
  root.setProperty("--ball-wrap-size", `${metrics.ballWrapSize}px`);
  root.setProperty("--center-size", `${metrics.centerSize}px`);
  root.setProperty("--ring-icon", `${metrics.ringIcon}px`);
  root.setProperty("--dock-icon", `${metrics.dockIcon}px`);
  root.setProperty("--inner-icon-ratio", `${metrics.innerIconRatio}`);
  root.setProperty("--dock-slot-width", `${metrics.dockSlotWidth}px`);
  root.setProperty("--dock-slot-gap", `${metrics.dockSlotGap}px`);
}

type DockViewState = {
  mode: DockDisplayMode | null;
  ringStyle: DockRingStyle;
  fullscreenOverlay: boolean;
  ballExpanded: boolean;
  settingsOpen: boolean;
  ringMotion: "prepare" | "in" | "out" | null;
};

type DockViewAction =
  | { type: "setMode"; mode: DockDisplayMode }
  | { type: "setRingStyle"; style: DockRingStyle }
  | { type: "setFullscreenOverlay"; enabled: boolean }
  | { type: "expandBall" }
  | { type: "collapseBallNow" }
  | { type: "prepareRingOpenMotion" }
  | { type: "startRingOpenMotion" }
  | { type: "finishRingOpenMotion" }
  | { type: "startRingCloseMotion" }
  | { type: "finishRingCloseMotion" }
  | { type: "setSettingsOpen"; open: boolean };

const INITIAL_VIEW_STATE: DockViewState = {
  mode: null,
  ringStyle: "astrolabe",
  fullscreenOverlay: true,
  ballExpanded: false,
  settingsOpen: false,
  ringMotion: null,
};

function dockViewReducer(state: DockViewState, action: DockViewAction): DockViewState {
  switch (action.type) {
    case "setMode":
      return state.mode === action.mode ? state : { ...state, mode: action.mode };
    case "setRingStyle":
      return state.ringStyle === action.style ? state : { ...state, ringStyle: action.style };
    case "setFullscreenOverlay":
      return state.fullscreenOverlay === action.enabled
        ? state
        : { ...state, fullscreenOverlay: action.enabled };
    case "expandBall":
      return state.ballExpanded ? state : { ...state, ballExpanded: true };
    case "collapseBallNow":
      return { ...state, ballExpanded: false, ringMotion: null };
    case "prepareRingOpenMotion":
      return { ...state, ringMotion: "prepare" };
    case "startRingOpenMotion":
      return state.ringMotion === "prepare" ? { ...state, ringMotion: "in" } : state;
    case "finishRingOpenMotion":
      return state.ringMotion === "in" || state.ringMotion === "prepare"
        ? { ...state, ringMotion: null }
        : state;
    case "startRingCloseMotion":
      return { ...state, ringMotion: "out" };
    case "finishRingCloseMotion":
      return state.ringMotion === "out"
        ? { ...state, ringMotion: null, ballExpanded: false }
        : state;
    case "setSettingsOpen":
      return state.settingsOpen === action.open ? state : { ...state, settingsOpen: action.open };
  }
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

export function Dock() {
  const { apps, setApps, loading, loadError, running, reload } = useDockApps();
  const focus = useFocusTimer();
  const [viewState, dispatch] = useReducer(dockViewReducer, INITIAL_VIEW_STATE);
  const { mode, ringStyle, fullscreenOverlay, ballExpanded, settingsOpen, ringMotion } = viewState;
  const [requestedTab, setRequestedTab] = useState<SettingsTab>("icons");
  const [layout, setLayout] = useState<DockLayout | null>(null);
  const [bouncingId, setBouncingId] = useState<string | null>(null);
  const [menu, setMenu] = useState<DockMenuState | null>(null);
  const [feedback, setFeedback] = useState<string | null>(null);
  const [dismissedLoadError, setDismissedLoadError] = useState<string | null>(null);
  const [toastFading, setToastFading] = useState(false);
  const [hoveredAppId, setHoveredAppId] = useState<string | null>(null);
  const [focusedRingAppId, setFocusedRingAppId] = useState<string | null>(null);
  const [keyOrbitStatus, setKeyOrbitStatus] = useState<KeyOrbitStatus>({
    enabled: false,
    permissionGranted: false,
    theme: "gold",
    filterMode: "all",
    excludedBundleIds: [],
    fontSize: "medium",
    duration: "medium",
    combineShortcuts: false,
    combineRepeats: false,
  });
  const [keyOrbitNotice, setKeyOrbitNotice] = useState<string | null>(null);

  const settingsRef = useRef<DockSettingsHandle>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const ringRef = useRef<HTMLElement>(null);
  const parallaxRef = useRef<HTMLDivElement>(null);
  const ringStyleRef = useRef<DockRingStyle>(ringStyle);
  ringStyleRef.current = ringStyle;
  const focusRef = useRef(focus);
  focusRef.current = focus;
  const settingsOpenRef = useRef(settingsOpen);
  settingsOpenRef.current = settingsOpen;
  const keyOrbitEnabledRef = useRef(keyOrbitStatus.enabled);
  keyOrbitEnabledRef.current = keyOrbitStatus.enabled;
  const contextMenuOpenRef = useRef(false);
  const ringBlankDownRef = useRef(false);
  const openingRef = useRef(new Set<string>());
  const bounceTimersRef = useRef(new Map<string, number>());
  const ringMotionTimerRef = useRef<number | undefined>(undefined);
  const toastTimerRef = useRef<number | undefined>(undefined);
  const toastFadeTimerRef = useRef<number | undefined>(undefined);
  const hoverTimerRef = useRef<number | undefined>(undefined);
  const optionDownRef = useRef(false);
  const dialogHoldRef = useRef(0);
  const lastFittedViewRef = useRef<DockView | null>(null);
  const revealRef = useRef(false);

  const showRing = mode === "ball" && ballExpanded;
  const showRingRef = useRef(showRing);
  showRingRef.current = showRing;
  const menuOpen = menu !== null;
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

  const dockApps = useMemo(() => apps.filter((app) => !app.isSelf), [apps]);

  const focusRingActive = focus.state.status !== "idle";

  useEffect(() => {
    void invoke("set_key_orbit_focus_ring", { active: focusRingActive }).catch(() => {});
  }, [focusRingActive]);

  useEffect(() => {
    pruneIconPreviewCache(dockApps);
  }, [dockApps]);

  useEffect(() => {
    const bounceTimers = bounceTimersRef.current;
    return () => {
      window.clearTimeout(ringMotionTimerRef.current);
      window.clearTimeout(toastTimerRef.current);
      window.clearTimeout(toastFadeTimerRef.current);
      window.clearTimeout(hoverTimerRef.current);
      for (const timer of bounceTimers.values()) {
        window.clearTimeout(timer);
      }
      bounceTimers.clear();
    };
  }, []);

  const clearHoverLabel = useCallback(() => {
    window.clearTimeout(hoverTimerRef.current);
    hoverTimerRef.current = undefined;
    setHoveredAppId(null);
    setFocusedRingAppId(null);
  }, []);

  const scheduleHoverLabel = useCallback((appId: string) => {
    window.clearTimeout(hoverTimerRef.current);
    hoverTimerRef.current = window.setTimeout(() => {
      hoverTimerRef.current = undefined;
      setHoveredAppId(appId);
    }, HOVER_LABEL_MS);
  }, []);

  const expandBall = useCallback(() => {
    dispatch({ type: "expandBall" });
  }, []);

  const windowDrag = useWindowDrag({
    onFeedback: setFeedback,
    onBallClick: expandBall,
  });

  const dismissMenu = useCallback(() => {
    setMenu(null);
  }, []);

  const showAppMenu = useCallback((appId: string, x: number, y: number, force: boolean) => {
    const target = dockApps.find((item) => item.id === appId);
    if (target && isFinderApp(target)) {
      setMenu({ appId, x, y, kind: "finder", force: false });
      return;
    }
    if (running[appId] !== "running") {
      setMenu(null);
      return;
    }
    setMenu({ appId, x, y, kind: "quit", force });
  }, [dockApps, running]);

  const sortDrag = useSortDrag({
    apps: dockApps,
    setApps,
    showRing,
    layout,
    listRef,
    ringRef,
    optionDownRef,
    onHoldMenu: showAppMenu,
    onDismissMenu: dismissMenu,
    onFeedback: setFeedback,
  });
  const sortIsSortingRef = useRef(sortDrag.isSorting);
  sortIsSortingRef.current = sortDrag.isSorting;

  const collapseRing = useCallback(() => {
    if (!showRing || ringMotion === "out") return;
    clearHoverLabel();
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      dispatch({ type: "collapseBallNow" });
      return;
    }
    dispatch({ type: "startRingCloseMotion" });
  }, [clearHoverLabel, ringMotion, showRing]);

  useEffect(() => {
    window.clearTimeout(ringMotionTimerRef.current);
    ringMotionTimerRef.current = undefined;
    if (ringMotion === "prepare") {
      const frame = window.requestAnimationFrame(() => {
        dispatch({ type: "startRingOpenMotion" });
      });
      return () => window.cancelAnimationFrame(frame);
    }
    if (ringMotion === "in") {
      const openMs = ringStyleRef.current === "classic" ? RING_CLASSIC_OPEN_MS : RING_COSMIC_OPEN_MS;
      ringMotionTimerRef.current = window.setTimeout(() => {
        dispatch({ type: "finishRingOpenMotion" });
      }, openMs + RING_MOTION_FALLBACK_PAD_MS);
      return () => {
        window.clearTimeout(ringMotionTimerRef.current);
        ringMotionTimerRef.current = undefined;
      };
    }
    if (ringMotion === "out") {
      const closeMs = ringStyleRef.current === "classic" ? RING_CLASSIC_CLOSE_MS : RING_COSMIC_CLOSE_MS;
      ringMotionTimerRef.current = window.setTimeout(() => {
        hideSurface();
        dispatch({ type: "finishRingCloseMotion" });
      }, closeMs + RING_MOTION_FALLBACK_PAD_MS);
      return () => {
        window.clearTimeout(ringMotionTimerRef.current);
        ringMotionTimerRef.current = undefined;
      };
    }
  }, [ringMotion]);

  // Mount-only global listeners that do not depend on view state.
  useEffect(() => {
    const trackAlt = (event: KeyboardEvent) => {
      optionDownRef.current = event.altKey;
      if (event.key !== "Escape") {
        setMenu((current) => (current && current.kind === "quit" ? { ...current, force: event.altKey } : current));
      }
    };
    const dismissOnPointerDown = (event: globalThis.PointerEvent) => {
      if (event.target instanceof Element && event.target.closest(".dock-menu")) return;
      setMenu(null);
    };
    const onFileDialog = (event: Event) => {
      const detail = (event as CustomEvent<number>).detail;
      dialogHoldRef.current = Math.max(0, dialogHoldRef.current + detail);
    };
    const clearScalesOnLeave = (event: globalThis.MouseEvent) => {
      if (event.relatedTarget === null && !sortDrag.isSorting() && listRef.current) {
        paintScales(listRef.current, null, null, null);
      }
    };
    window.addEventListener("keydown", trackAlt);
    window.addEventListener("keyup", trackAlt);
    window.addEventListener("pointerdown", dismissOnPointerDown);
    document.addEventListener("mouseout", clearScalesOnLeave);
    window.addEventListener("icon-manager-file-dialog", onFileDialog);
    return () => {
      window.removeEventListener("keydown", trackAlt);
      window.removeEventListener("keyup", trackAlt);
      window.removeEventListener("pointerdown", dismissOnPointerDown);
      document.removeEventListener("mouseout", clearScalesOnLeave);
      window.removeEventListener("icon-manager-file-dialog", onFileDialog);
    };
  }, [sortDrag.isSorting]);

  // View-aware Escape and blur listeners.
  useEffect(() => {
    const onEscape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      setMenu(null);
      if (!menuOpen && showRing && !settingsOpen && dialogHoldRef.current === 0 && !sortDrag.isSorting()) {
        collapseRing();
      }
    };
    const onBlur = () => {
      setFocusedRingAppId(null);
      if (parallaxRef.current) {
        parallaxRef.current.style.setProperty("--star-px", "0px");
        parallaxRef.current.style.setProperty("--star-py", "0px");
      }
      if (!sortDrag.isSorting()) {
        if (listRef.current) paintScales(listRef.current, null, null, null);
        if (ringRef.current) paintScales(ringRef.current, null, null, null);
      }
      if (
        showRing
        && !settingsOpen
        && dialogHoldRef.current === 0
        && !contextMenuOpenRef.current
        && !sortDrag.isSorting()
        && !windowDrag.movingRef.current
      ) {
        collapseRing();
        setMenu(null);
      }
    };
    window.addEventListener("keydown", onEscape);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("keydown", onEscape);
      window.removeEventListener("blur", onBlur);
    };
  }, [collapseRing, menuOpen, settingsOpen, showRing, sortDrag.isSorting, windowDrag.movingRef]);

  const refreshKeyOrbitStatus = useCallback(async () => {
    try {
      const status = await invoke<KeyOrbitStatus>("get_key_orbit_status");
      setKeyOrbitStatus(status);
      if (status.permissionGranted) {
        setKeyOrbitNotice(null);
      }
      return status;
    } catch {
      return null;
    }
  }, []);

  useEffect(() => {
    let active = true;
    void invoke<DockDisplayMode>("get_dock_display_mode").then(
      (saved) => { if (active) dispatch({ type: "setMode", mode: saved }); },
      (error) => {
        if (active) {
          dispatch({ type: "setMode", mode: "dock" });
          setFeedback(catalogError(error).message);
        }
      },
    );
    void invoke<DockRingStyle>("get_dock_ring_style").then(
      (saved) => { if (active) dispatch({ type: "setRingStyle", style: saved }); },
      () => {},
    );
    void invoke<boolean>("get_fullscreen_overlay").then(
      (saved) => { if (active) dispatch({ type: "setFullscreenOverlay", enabled: saved }); },
      () => {},
    );
    void refreshKeyOrbitStatus();
    const refreshOnFocus = () => {
      if (active) void refreshKeyOrbitStatus();
    };
    const refreshOnVisible = () => {
      if (active && !document.hidden) void refreshKeyOrbitStatus();
    };
    window.addEventListener("focus", refreshOnFocus);
    document.addEventListener("visibilitychange", refreshOnVisible);
    const keyOrbitSubscription = listen<KeyOrbitStatus>("key-orbit-status-changed", ({ payload }) => {
      if (!active) return;
      setKeyOrbitStatus(payload);
      if (payload.permissionGranted) {
        setKeyOrbitNotice(null);
      }
    });
    void keyOrbitSubscription.catch(() => {});
    const subscription = listen<DockLayout>("dock-layout-changed", ({ payload }) => {
      if (!active) return;
      setLayout((current) => {
        if (!current || current.view === payload.view) {
          lastFittedViewRef.current = payload.view;
          return payload;
        }
        return current;
      });
    });
    void subscription.catch(() => {});
    const actionSubscription = listen<string>("dock-context-action", ({ payload }) => {
      if (!active) return;
      switch (payload) {
        case "focus:start:25":
          focusRef.current.start(25);
          break;
        case "focus:start:45":
          focusRef.current.start(45);
          break;
        case "focus:start:60":
          focusRef.current.start(60);
          break;
        case "focus:toggle":
          focusRef.current.togglePause();
          break;
        case "focus:stop":
          focusRef.current.stop();
          break;
        case "focus:ack":
          focusRef.current.acknowledge();
          break;
        case "key-orbit:toggle": {
          const target = !keyOrbitEnabledRef.current;
          setFeedback(null);
          setKeyOrbitNotice(null);
          void invoke<KeyOrbitStatus>("set_key_orbit_enabled", { enabled: target }).then(
            (status) => {
              if (!active) return;
              setKeyOrbitStatus(status);
              setKeyOrbitNotice(null);
            },
            (error) => {
              if (!active) return;
              void refreshKeyOrbitStatus();
              setFeedback(null);
              setKeyOrbitNotice(catalogError(error).message);
              if (settingsOpenRef.current && settingsRef.current) {
                settingsRef.current.selectTab("general");
              } else {
                setRequestedTab("general");
                dispatch({ type: "setSettingsOpen", open: true });
              }
            },
          );
          break;
        }
        case "ring:collapse-for-key": {
          if (
            showRingRef.current
            && !settingsOpenRef.current
            && dialogHoldRef.current === 0
            && !sortIsSortingRef.current()
          ) {
            setFocusedRingAppId(null);
            setMenu(null);
            window.clearTimeout(ringMotionTimerRef.current);
            dispatch({ type: "collapseBallNow" });
          }
          break;
        }
        case "tab:tools":
        case "tab:icons":
        case "tab:general": {
          const target: SettingsTab = payload === "tab:tools"
            ? "tools"
            : payload === "tab:general"
              ? "general"
              : "icons";
          setFeedback(null);
          if (settingsOpenRef.current && settingsRef.current) {
            settingsRef.current.selectTab(target);
          } else {
            setRequestedTab(target);
            dispatch({ type: "setSettingsOpen", open: true });
          }
          break;
        }
      }
    });
    void actionSubscription.catch(() => {});
    return () => {
      active = false;
      window.removeEventListener("focus", refreshOnFocus);
      document.removeEventListener("visibilitychange", refreshOnVisible);
      void keyOrbitSubscription.then((unlisten) => unlisten()).catch(() => {});
      void subscription.then((unlisten) => unlisten()).catch(() => {});
      void actionSubscription.then((unlisten) => unlisten()).catch(() => {});
    };
  }, [refreshKeyOrbitStatus]);

  useEffect(() => {
    if (mode === null || windowDrag.windowMoving) return;
    const previousView = lastFittedViewRef.current;
    const cross = previousView !== null && isRingView(previousView) !== isRingView(view);
    if (cross) hideSurface();
    let active = true;
    void invoke<DockLayout>("fit_dock_window", { view }).then(
      (next) => {
        if (!active) return;
        lastFittedViewRef.current = next.view;
        if (cross) revealRef.current = true;
        if (cross && isRingView(view) && !window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
          dispatch({ type: "prepareRingOpenMotion" });
        }
        setLayout(next);
      },
      (error) => {
        if (cross) showSurface();
        if (active) {
          setLayout((current) => {
            const fallback = current ?? INITIAL_LAYOUT;
            lastFittedViewRef.current = fallback.view;
            return fallback;
          });
          setFeedback(catalogError(error).message);
        }
      },
    );
    return () => { active = false; };
  }, [view, mode, dockApps.length, windowDrag.windowMoving]);

  useLayoutEffect(() => {
    if (layout?.metrics) {
      applyDockMetrics(layout.metrics);
    }
  }, [layout?.metrics]);

  useLayoutEffect(() => {
    if (!revealRef.current) return;
    revealRef.current = false;
    showSurface();
  });

  function openApp(appId: string) {
    if (openingRef.current.has(appId)) return;
    const shouldBounce = running[appId] === "notRunning";
    openingRef.current.add(appId);
    if (shouldBounce) {
      setBouncingId(appId);
      const existingTimer = bounceTimersRef.current.get(appId);
      if (existingTimer !== undefined) window.clearTimeout(existingTimer);
      const timer = window.setTimeout(() => {
        bounceTimersRef.current.delete(appId);
        setBouncingId((current) => (current === appId ? null : current));
      }, BOUNCE_TIMEOUT_MS);
      bounceTimersRef.current.set(appId, timer);
    }
    setFeedback(null);
    void invoke("launch_dock_app", { appId }).catch((error: unknown) => {
      setFeedback(catalogError(error).message);
    }).finally(() => {
      const timer = bounceTimersRef.current.get(appId);
      if (timer !== undefined) {
        window.clearTimeout(timer);
        bounceTimersRef.current.delete(appId);
      }
      openingRef.current.delete(appId);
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

  function newFinderWindow(appId: string) {
    setMenu(null);
    setFeedback(null);
    void openNewFinderWindow(appId).catch((error: unknown) => {
      setFeedback(catalogError(error).message);
    });
  }

  function openManagement(initialTab?: SettingsTab) {
    if (settingsOpen) {
      if (initialTab && settingsRef.current) {
        settingsRef.current.selectTab(initialTab);
      } else if (settingsRef.current) {
        settingsRef.current.requestClose();
      } else {
        dispatch({ type: "setSettingsOpen", open: false });
      }
    } else {
      setFeedback(null);
      if (initialTab) setRequestedTab(initialTab);
      dispatch({ type: "setSettingsOpen", open: true });
    }
  }

  function openDockContextMenu(event: MouseEvent<HTMLElement>) {
    event.preventDefault();
    event.stopPropagation();
    clearHoverLabel();
    sortDrag.cancelPendingHold();
    setMenu(null);
    contextMenuOpenRef.current = true;
    const status = focus.state.status;
    const remainingLabel = status === "running" || status === "paused"
      ? focus.formattedRemaining
      : null;
    void invoke("show_dock_context_menu", {
      focus: { status, remainingLabel },
    }).catch((error: unknown) => {
      setFeedback(catalogError(error).message);
    }).finally(() => {
      window.setTimeout(() => {
        contextMenuOpenRef.current = false;
      }, 80);
    });
  }

  function handleAppContextMenu(event: MouseEvent<HTMLButtonElement>, appId: string) {
    event.preventDefault();
    clearHoverLabel();
    sortDrag.cancelPendingHold();
    sortDrag.markSuppressClick();
    showAppMenu(appId, event.clientX, event.clientY, event.altKey || optionDownRef.current);
  }

  function handleAppClick(event: MouseEvent<HTMLButtonElement>, appId: string) {
    if (sortDrag.shouldIgnoreClick(event)) return;
    openApp(appId);
  }

  useEffect(() => {
    if (menuOpen || sortDrag.draggedId !== null) {
      clearHoverLabel();
    }
  }, [clearHoverLabel, menuOpen, sortDrag.draggedId]);

  useEffect(() => {
    if (ringStyle === "classic" && parallaxRef.current) {
      parallaxRef.current.style.setProperty("--star-px", "0px");
      parallaxRef.current.style.setProperty("--star-py", "0px");
    }
  }, [ringStyle]);

  const byId = new Map(dockApps.map((app) => [app.id, app]));
  const visibleApps = sortDrag.dragOrder
    ? sortDrag.dragOrder.flatMap((id) => {
      const app = byId.get(id);
      return app ? [app] : [];
    })
    : dockApps;
  const activeLoadError = loadError && loadError !== dismissedLoadError ? loadError : null;
  const message = activeLoadError ?? feedback;
  const ringOnScreen = mode === "ball"
    && layout != null
    && isRingView(layout.view)
    && layout.center != null;

  const dismissMessage = useCallback(() => {
    window.clearTimeout(toastTimerRef.current);
    window.clearTimeout(toastFadeTimerRef.current);
    setToastFading(false);
    setFeedback(null);
    if (loadError) setDismissedLoadError(loadError);
  }, [loadError]);

  useEffect(() => {
    window.clearTimeout(toastTimerRef.current);
    window.clearTimeout(toastFadeTimerRef.current);
    setToastFading(false);
    if (!ringOnScreen || !message) return;
    toastTimerRef.current = window.setTimeout(() => {
      setToastFading(true);
      toastFadeTimerRef.current = window.setTimeout(() => {
        dismissMessage();
      }, TOAST_FADE_MS);
    }, TOAST_VISIBLE_MS);
    return () => {
      window.clearTimeout(toastTimerRef.current);
      window.clearTimeout(toastFadeTimerRef.current);
    };
  }, [dismissMessage, message, ringOnScreen]);

  if (mode === null || !layout) return null;

  const { centerSize, ringIcon } = layout.metrics;
  const focusVisual = {
    status: focus.state.status,
    progress: focus.progress,
    remainingSeconds: focus.state.remainingSeconds,
  };
  const focusReminderActive = focus.state.status === "completed";
  const focusHint = focus.state.status === "running"
    ? `专注中 · ${focus.formattedRemaining}`
    : focus.state.status === "paused"
      ? `已暂停 · ${focus.formattedRemaining}`
      : focusReminderActive
        ? EYE_CARE_REMINDER
        : null;
  const ringRadii: number[] = [];
  for (const slot of layout.ring ?? []) {
    if (!ringRadii.some((radius) => Math.abs(radius - slot.radius) < 1)) {
      ringRadii.push(slot.radius);
    }
  }
  const outerRingRadius = ringRadii.length > 0 ? Math.max(...ringRadii) : 0;
  const diskRadius = outerRingRadius > 0
    ? Math.min(outerRingRadius + ringIcon / 2 + 14, Math.min(layout.dock.width, layout.dock.height) / 2 - 2)
    : Math.min(layout.dock.width, layout.dock.height) / 2 - 8;
  const activeHoverAppId = !menuOpen && sortDrag.draggedId === null ? hoveredAppId : null;
  const hoveredRingIndex = activeHoverAppId
    ? visibleApps.findIndex((app) => app.id === activeHoverAppId)
    : -1;
  const hoveredRingApp = hoveredRingIndex >= 0 ? visibleApps[hoveredRingIndex] : null;
  const hoveredRingPoint = hoveredRingIndex >= 0 ? layout.ring?.[hoveredRingIndex] : undefined;
  const ringLabelStyle = hoveredRingPoint && layout.center
    ? (() => {
      const dx = hoveredRingPoint.x - layout.center.x;
      const dy = hoveredRingPoint.y - layout.center.y;
      const dist = Math.hypot(dx, dy) || 1;
      const offset = ringIcon * 0.72 + 14;
      const left = Math.min(Math.max(hoveredRingPoint.x + (dx / dist) * offset, 44), layout.dock.width - 44);
      const top = Math.min(Math.max(hoveredRingPoint.y + (dy / dist) * offset, 16), layout.dock.height - 16);
      return { left, top };
    })()
    : undefined;
  const ringToastTop = layout.center
    ? Math.min(layout.center.y + centerSize / 2 + 8, Math.max(8, layout.dock.height - 54))
    : 8;

  const isCosmic = ringStyle !== "classic";
  const ringClassName = [
    "dock-ring",
    `dock-ring--${ringStyle}`,
    isCosmic ? "is-cosmic" : "",
    ringMotion === "prepare"
      ? "is-preparing"
      : ringMotion === "in"
        ? "is-opening"
        : ringMotion === "out"
          ? "is-closing"
          : "",
  ].filter(Boolean).join(" ");

  const activeFocusId = isCosmic && !menuOpen && sortDrag.draggedId === null ? focusedRingAppId : null;
  const focusedRingIndex = activeFocusId
    ? visibleApps.findIndex((app) => app.id === activeFocusId)
    : -1;
  const focusedRingPoint = focusedRingIndex >= 0 ? layout.ring?.[focusedRingIndex] : undefined;
  const focusTarget = focusedRingPoint && layout.center
    ? { x: focusedRingPoint.x - layout.center.x, y: focusedRingPoint.y - layout.center.y }
    : null;

  function updateParallax(clientX: number | null, clientY: number | null) {
    const stage = parallaxRef.current;
    if (!stage) return;
    if (
      clientX === null
      || clientY === null
      || !isCosmic
      || !ringRef.current
      || !layout?.center
      || window.matchMedia("(prefers-reduced-motion: reduce)").matches
    ) {
      stage.style.setProperty("--star-px", "0px");
      stage.style.setProperty("--star-py", "0px");
      return;
    }
    const rect = ringRef.current.getBoundingClientRect();
    const dx = clientX - rect.left - layout.center.x;
    const dy = clientY - rect.top - layout.center.y;
    const radius = Math.max(1, diskRadius);
    const nx = Math.max(-1, Math.min(1, dx / radius));
    const ny = Math.max(-1, Math.min(1, dy / radius));
    stage.style.setProperty("--star-px", `${(-nx * 3.4).toFixed(2)}px`);
    stage.style.setProperty("--star-py", `${(-ny * 3.4).toFixed(2)}px`);
  }

  return (
    <>
      {mode === "ball" && !ringOnScreen && (
        <div className="dock-ball-wrap" style={layout.dock}>
          <button
            type="button"
            className="dock-ball"
            aria-label={
              focusHint
                ? `展开 Icon Manager 程序坞（${focusHint}）`
                : message
                  ? `展开 Icon Manager 程序坞（有未读提示：${message}）`
                  : "展开 Icon Manager 程序坞"
            }
            title={focusHint ?? message ?? "点击展开 · 右键菜单"}
            onContextMenu={openDockContextMenu}
            {...windowDrag.ballPointerHandlers}
          >
            <YinYangBall focus={focusVisual} />
          </button>
          {message && (
            <span className="dock-ball-badge" role="status" aria-label="有未读提示" title={message}>!</span>
          )}
          {!message && focusReminderActive && (
            <button
              type="button"
              className="dock-ball-focus-badge"
              aria-label={`${EYE_CARE_REMINDER}，点击确认`}
              title={`${EYE_CARE_REMINDER}（点击确认）`}
              onPointerDown={(event) => event.stopPropagation()}
              onClick={(event) => {
                event.stopPropagation();
                focus.acknowledge();
              }}
            >
              休
            </button>
          )}
        </div>
      )}
      {ringOnScreen && layout.center && (
        <section
          ref={ringRef}
          className={ringClassName}
          style={layout.dock}
          aria-label="Icon Manager 程序坞"
          onPointerDown={(event) => {
            if (event.target !== event.currentTarget || event.button !== 0 || !layout.center) {
              ringBlankDownRef.current = false;
              return;
            }
            const rect = event.currentTarget.getBoundingClientRect();
            const px = event.clientX - rect.left;
            const py = event.clientY - rect.top;
            ringBlankDownRef.current = Math.hypot(px - layout.center.x, py - layout.center.y) <= diskRadius;
          }}
          onClick={(event) => {
            const isBlank = ringBlankDownRef.current && event.target === event.currentTarget;
            ringBlankDownRef.current = false;
            if (!isBlank || sortDrag.isSorting()) return;
            clearHoverLabel();
            if (settingsOpen && settingsRef.current) {
              settingsRef.current.requestClose();
              return;
            }
            collapseRing();
          }}
          onPointerLeave={() => {
            clearHoverLabel();
            updateParallax(null, null);
            if (!sortDrag.isSorting() && ringRef.current) {
              paintScales(ringRef.current, null, null, null);
            }
          }}
          onPointerMove={(event) => {
            sortDrag.moveSort(event);
            updateParallax(event.clientX, event.clientY);
            if (ringRef.current && ringMotion === null) {
              paintScales(ringRef.current, event.clientX, event.clientY, sortDrag.activeDragId());
            }
          }}
          onPointerUp={(event) => sortDrag.finishSort(event)}
          onPointerCancel={(event) => sortDrag.finishSort(event, true)}
          onLostPointerCapture={(event) => sortDrag.finishSort(event, true)}
        >
          <div
            className="dock-ring-orbit-layer"
            style={{ transformOrigin: `${layout.center.x}px ${layout.center.y}px` }}
            onAnimationEnd={(event) => {
              if (event.target !== event.currentTarget) return;
              if (event.animationName === "dock-ring-swirl-in" && ringMotion === "in") {
                dispatch({ type: "finishRingOpenMotion" });
              } else if (event.animationName === "dock-ring-swirl-out" && ringMotion === "out") {
                hideSurface();
                dispatch({ type: "finishRingCloseMotion" });
              }
            }}
          >
            <div
              className="dock-ring-disk"
              aria-hidden="true"
              style={{
                left: layout.center.x - diskRadius,
                top: layout.center.y - diskRadius,
                width: diskRadius * 2,
                height: diskRadius * 2,
              }}
            >
              <RingStarfield
                ringStyle={ringStyle}
                diskRadius={diskRadius}
                centerSize={centerSize}
                ringRadii={ringRadii}
                focusTarget={focusTarget}
                parallaxRef={parallaxRef}
                opening={ringMotion === "in"}
              />
            </div>
            {visibleApps.map((app, index) => {
              const point = layout.ring?.[index];
              if (!point) return null;
              const dragging = sortDrag.draggedId === app.id;
              const starFocused = activeFocusId === app.id;
              const slotStyle: CSSProperties = {
                left: point.x - ringIcon / 2,
                top: point.y - ringIcon / 2,
              };
              const slotClass = [
                "dock-ring-slot",
                dragging ? "dock-slot-gap" : "",
                starFocused ? "is-star-focused" : "",
              ].filter(Boolean).join(" ");
              return (
                <div
                  key={app.id}
                  className={slotClass}
                  data-dock-id={app.id}
                  style={slotStyle}
                >
                  {!dragging && (
                    <DockAppButton
                      app={app}
                      status={running[app.id] ?? "unknown"}
                      bouncing={bouncingId === app.id}
                      onPointerDown={(event) => {
                        clearHoverLabel();
                        sortDrag.startSort(event, app.id);
                      }}
                      onPointerEnter={() => {
                        setFocusedRingAppId(app.id);
                        scheduleHoverLabel(app.id);
                      }}
                      onPointerLeave={clearHoverLabel}
                      onContextMenu={(event) => handleAppContextMenu(event, app.id)}
                      onClick={(event) => handleAppClick(event, app.id)}
                      onIconWarning={setFeedback}
                    />
                  )}
                </div>
              );
            })}
          </div>
          <button
            type="button"
            className="dock-ring-center"
            style={{ left: layout.center.x - centerSize / 2, top: layout.center.y - centerSize / 2 }}
            aria-label={focusHint ? `收起程序坞（${focusHint}）` : "收起程序坞"}
            title={focusHint ? `${focusHint}（右键打开菜单）` : "收起（右键打开菜单）"}
            onContextMenu={openDockContextMenu}
            onClick={() => {
              if (sortDrag.isSorting()) return;
              clearHoverLabel();
              if (settingsOpen && settingsRef.current) {
                settingsRef.current.requestClose();
                return;
              }
              collapseRing();
            }}
          >
            <YinYangBall focus={focusVisual} />
          </button>
          {hoveredRingApp && ringLabelStyle && (
            <span className="dock-label dock-label-ring" role="tooltip" style={ringLabelStyle}>
              {hoveredRingApp.name}
            </span>
          )}
          {(message || focusReminderActive) && (
            <button
              type="button"
              className={[
                "dock-ring-toast",
                toastFading ? "is-fading" : "",
                !message && focusReminderActive ? "is-focus-reminder" : "",
              ].filter(Boolean).join(" ")}
              style={{ top: ringToastTop }}
              role="status"
              title={message ? `${message}（点击关闭）` : `${EYE_CARE_REMINDER}（点击确认）`}
              onPointerDown={(event) => event.stopPropagation()}
              onClick={(event) => {
                event.stopPropagation();
                if (message) dismissMessage();
                else focus.acknowledge();
              }}
            >
              <span className="dock-ring-toast-text">{message ?? EYE_CARE_REMINDER}</span>
              <span className="dock-ring-toast-close" aria-hidden="true">×</span>
            </button>
          )}
        </section>
      )}
      <section
        className="dock"
        hidden={mode === "ball" || showRing}
        style={layout.dock}
        aria-label="Icon Manager 程序坞"
        onPointerLeave={() => {
          if (!sortDrag.isSorting() && listRef.current) paintScales(listRef.current, null, null, null);
        }}
      >
        <div className="dock-message-area">
          {message ? (
            <div className="dock-message" role="status" title={message}>{message}</div>
          ) : focusReminderActive ? (
            <button
              type="button"
              className="dock-focus-reminder"
              role="status"
              title={`${EYE_CARE_REMINDER}（点击确认）`}
              onClick={focus.acknowledge}
            >
              {EYE_CARE_REMINDER}
            </button>
          ) : null}
        </div>
        <div
          className="dock-tray"
          onPointerDown={(event) => {
            if (event.target === event.currentTarget) windowDrag.startWindowDrag(event);
          }}
        >
          <div
            className="dock-grip"
            title="拖动程序坞（右键打开菜单）"
            onPointerDown={windowDrag.startWindowDrag}
            onContextMenu={openDockContextMenu}
            aria-hidden="true"
          >
            <span />
          </div>
          {focus.state.status !== "idle" && (
            <button
              type="button"
              className={focusReminderActive ? "dock-focus-pill is-completed" : "dock-focus-pill"}
              title={focusReminderActive ? `${EYE_CARE_REMINDER}（点击确认）` : `${focusHint ?? "专注计时"}（点击打开效率工具，右键打开菜单）`}
              onPointerDown={(event) => event.stopPropagation()}
              onContextMenu={openDockContextMenu}
              onClick={(event) => {
                event.stopPropagation();
                if (focusReminderActive) focus.acknowledge();
                else openManagement("tools");
              }}
            >
              {focusReminderActive ? "休息" : focus.formattedRemaining}
            </button>
          )}
          <div
            ref={listRef}
            className="dock-items"
            aria-label="已管理应用"
            onPointerDown={(event) => {
              if (event.target === event.currentTarget) windowDrag.startWindowDrag(event);
            }}
            onPointerMove={(event) => {
              sortDrag.moveSort(event);
              if (listRef.current) {
                paintScales(listRef.current, event.clientX, null, sortDrag.activeDragId());
              }
            }}
            onPointerUp={(event) => sortDrag.finishSort(event)}
            onPointerCancel={(event) => sortDrag.finishSort(event, true)}
            onLostPointerCapture={(event) => sortDrag.finishSort(event, true)}
            onPointerLeave={(event) => {
              clearHoverLabel();
              if (!sortDrag.isSorting() && listRef.current) paintScales(listRef.current, null, null, null);
              if (!sortDrag.isSorting()) sortDrag.finishSort(event, true);
            }}
          >
            {visibleApps.length === 0 && (
              <span className="dock-empty">
                {loading ? "正在读取应用…" : loadError ? "应用列表不可用" : "还没有添加应用"}
              </span>
            )}
            {visibleApps.map((app) => {
              const dragging = sortDrag.draggedId === app.id;
              return (
                <div key={app.id} className={dragging ? "dock-slot dock-slot-gap" : "dock-slot"} data-dock-id={app.id}>
                  {!dragging && activeHoverAppId === app.id && (
                    <span className="dock-label dock-label-bar" role="tooltip">{app.name}</span>
                  )}
                  {!dragging && (
                    <DockAppButton
                      app={app}
                      status={running[app.id] ?? "unknown"}
                      bouncing={bouncingId === app.id}
                      onPointerDown={(event) => {
                        clearHoverLabel();
                        sortDrag.startSort(event, app.id);
                      }}
                      onPointerEnter={() => scheduleHoverLabel(app.id)}
                      onPointerLeave={clearHoverLabel}
                      onContextMenu={(event) => handleAppContextMenu(event, app.id)}
                      onClick={(event) => handleAppClick(event, app.id)}
                      onIconWarning={setFeedback}
                    />
                  )}
                </div>
              );
            })}
          </div>
          <button
            className="dock-settings"
            type="button"
            aria-label="设置"
            title="设置（右键打开快捷菜单）"
            aria-expanded={settingsOpen}
            aria-controls={settingsOpen ? "dock-settings-panel" : undefined}
            onContextMenu={openDockContextMenu}
            onClick={() => openManagement()}
          >
            <SettingsIcon />
          </button>
        </div>
      </section>
      {sortDrag.draggedApp && (
        <div
          ref={sortDrag.ghostRef}
          className={showRing ? "dock-ghost dock-ghost-ring" : "dock-ghost"}
          style={sortDrag.ghostInitialStyle}
        >
          <DockImage app={sortDrag.draggedApp} iconWarning={setFeedback} />
        </div>
      )}
      {menu && (
        <DockMenu
          key={`${menu.appId}:${menu.x}:${menu.y}`}
          menu={menu}
          onQuit={quitApp}
          onNewFinderWindow={newFinderWindow}
        />
      )}
      {settingsOpen && layout.panel && (
        <DockSettings
          key={requestedTab}
          ref={settingsRef}
          style={layout.panel}
          apps={apps}
          loading={loading}
          loadError={loadError}
          reload={reload}
          initialTab={requestedTab}
          focus={focus}
          keyOrbitStatus={keyOrbitStatus}
          keyOrbitNotice={keyOrbitNotice}
          onClearKeyOrbitNotice={() => setKeyOrbitNotice(null)}
          onRefreshKeyOrbitStatus={refreshKeyOrbitStatus}
          onKeyOrbitStatusChanged={setKeyOrbitStatus}
          mode={mode}
          onModeChanged={(next) => dispatch({ type: "setMode", mode: next })}
          ringStyle={ringStyle}
          onRingStyleChanged={(next) => dispatch({ type: "setRingStyle", style: next })}
          fullscreenOverlay={fullscreenOverlay}
          onFullscreenOverlayChanged={(enabled) => dispatch({ type: "setFullscreenOverlay", enabled })}
          onClose={() => dispatch({ type: "setSettingsOpen", open: false })}
        />
      )}
    </>
  );
}
