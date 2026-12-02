import { invoke } from "@tauri-apps/api/core";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type Dispatch,
  type MouseEvent,
  type PointerEvent,
  type RefObject,
  type SetStateAction,
} from "react";
import { catalogError } from "../catalog";
import {
  findHoveredIconIndex,
  iconScale,
  insertionIndex,
  placeOnRing,
  ringQuietRadius,
  ringSlotIndex,
  ringSlotIndexForLayout,
  scaleAroundRing,
  type DockLayout,
} from "../dock-layout";
import type { AppEntry } from "../types/models";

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

const SORT_THRESHOLD = 6;
const HOLD_MS = 500;

function writeHoverState(slot: HTMLElement, scale: number, hovered: boolean) {
  const next = (Math.round(scale * 100) / 100).toFixed(2);
  if (slot.style.getPropertyValue("--dock-scale") !== next) {
    slot.style.setProperty("--dock-scale", next);
  }
  if (hovered) {
    if (slot.dataset.hovered !== "true") {
      slot.dataset.hovered = "true";
    }
  } else if (slot.dataset.hovered !== undefined) {
    delete slot.dataset.hovered;
  }
}

export function paintScales(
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
    const hitNode = slot.querySelector<HTMLElement>(".dock-app") ?? slot;
    const bounds = hitNode.getBoundingClientRect();
    const hitRadius = pointerY === null
      ? bounds.width / 2
      : Math.min(bounds.width, bounds.height) / 2;
    return {
      slot,
      id: slot.dataset.dockId ?? "",
      x: bounds.left + bounds.width / 2,
      y: bounds.top + bounds.height / 2,
      hitRadius,
    };
  });
  const innerRadius = center && icons.length > 0
    ? icons.reduce((min, icon) => Math.min(min, Math.hypot(icon.x - center.x, icon.y - center.y)), Infinity)
    : 0;
  const pointerFromCenter = center && pointerX !== null && pointerY !== null
    ? Math.hypot(pointerX - center.x, pointerY - center.y)
    : null;
  const draggedIndex = draggedId === null
    ? -1
    : icons.findIndex((icon) => icon.id === draggedId);
  const inRingQuietZone = pointerFromCenter !== null && pointerFromCenter <= ringQuietRadius(innerRadius);
  const hoveredIndex = pointerX === null || inRingQuietZone
    ? -1
    : findHoveredIconIndex(icons, pointerX, pointerY, draggedIndex);

  for (let i = 0; i < icons.length; i += 1) {
    const icon = icons[i];
    if (i !== hoveredIndex || pointerX === null) {
      writeHoverState(icon.slot, 1, false);
      continue;
    }
    const distance = pointerY === null
      ? Math.abs(pointerX - icon.x)
      : Math.hypot(pointerX - icon.x, pointerY - icon.y);
    const scale = pointerFromCenter === null
      ? iconScale(distance, icon.hitRadius)
      : scaleAroundRing(pointerFromCenter, distance, innerRadius, icon.hitRadius);
    writeHoverState(icon.slot, scale, scale > 1);
  }
}

type UseSortDragOptions = {
  apps: AppEntry[];
  setApps: Dispatch<SetStateAction<AppEntry[]>>;
  showRing: boolean;
  layout: DockLayout | null;
  listRef: RefObject<HTMLDivElement | null>;
  ringRef: RefObject<HTMLElement | null>;
  optionDownRef: RefObject<boolean>;
  onHoldMenu: (appId: string, x: number, y: number, force: boolean) => void;
  onDismissMenu: () => void;
  onFeedback: (message: string | null) => void;
};

export function useSortDrag({
  apps,
  setApps,
  showRing,
  layout,
  listRef,
  ringRef,
  optionDownRef,
  onHoldMenu,
  onDismissMenu,
  onFeedback,
}: UseSortDragOptions) {
  const dragRef = useRef<SortDrag | null>(null);
  const ghostRef = useRef<HTMLDivElement>(null);
  const suppressClickRef = useRef(false);
  const savingRef = useRef(false);
  const holdTimerRef = useRef<number | undefined>(undefined);

  const [dragOrder, setDragOrder] = useState<string[] | null>(null);
  const [draggedId, setDraggedId] = useState<string | null>(null);
  const [ghostInitialStyle, setGhostInitialStyle] = useState<CSSProperties | undefined>(undefined);

  useEffect(() => () => {
    window.clearTimeout(holdTimerRef.current);
  }, []);

  const placeGhost = useCallback((clientX: number, clientY: number) => {
    const current = dragRef.current;
    if (!current) return;
    current.latestX = clientX;
    current.latestY = clientY;
    const node = ghostRef.current;
    if (!node) return;
    node.style.left = `${current.originLeft + clientX - current.x}px`;
    node.style.top = `${current.originTop + clientY - current.y}px`;
    node.style.width = `${current.width}px`;
    node.style.height = `${current.height}px`;
  }, []);

  const draggedApp = draggedId ? apps.find((app) => app.id === draggedId) ?? null : null;

  useLayoutEffect(() => {
    if (!draggedApp) return;
    if (dragRef.current) placeGhost(dragRef.current.latestX, dragRef.current.latestY);
  }, [draggedApp, placeGhost]);

  const cancelPendingHold = useCallback(() => {
    window.clearTimeout(holdTimerRef.current);
    dragRef.current = null;
  }, []);

  const markSuppressClick = useCallback(() => {
    suppressClickRef.current = true;
  }, []);

  const isSorting = useCallback(() => Boolean(dragRef.current?.order), []);

  const activeDragId = useCallback(() => (dragRef.current?.order ? dragRef.current.appId : null), []);

  const shouldIgnoreClick = useCallback((event: MouseEvent<HTMLButtonElement>) => {
    // Pointer-up after a reorder or menu still produces a click on the button.
    if (event.detail !== 0 && suppressClickRef.current) {
      suppressClickRef.current = false;
      return true;
    }
    return event.metaKey || event.ctrlKey || savingRef.current;
  }, []);

  const startSort = useCallback((event: PointerEvent<HTMLButtonElement>, appId: string) => {
    if (event.button !== 0 || !event.isPrimary || event.ctrlKey || event.metaKey || savingRef.current) return;
    if (apps.find((app) => app.id === appId)?.isSelf) return;
    suppressClickRef.current = false;
    const art = event.currentTarget.querySelector(".dock-app-art");
    const bounds = art?.getBoundingClientRect();
    dragRef.current = {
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
    window.clearTimeout(holdTimerRef.current);
    const altKey = event.altKey;
    holdTimerRef.current = window.setTimeout(() => {
      const current = dragRef.current;
      if (!current || current.order || current.appId !== appId) return;
      dragRef.current = null;
      suppressClickRef.current = true;
      onHoldMenu(appId, current.x, current.y, altKey || optionDownRef.current);
    }, HOLD_MS);
  }, [apps, onHoldMenu, optionDownRef]);

  const moveSort = useCallback((event: PointerEvent<HTMLElement>) => {
    const current = dragRef.current;
    const list = (showRing ? ringRef.current : listRef.current) ?? listRef.current;
    if (!current || event.pointerId !== current.pointerId || !list) return;
    if (!current.order) {
      if (Math.hypot(event.clientX - current.x, event.clientY - current.y) < SORT_THRESHOLD) return;
      window.clearTimeout(holdTimerRef.current);
      list.setPointerCapture(event.pointerId);
      suppressClickRef.current = true;
      onDismissMenu();
      const index = apps.findIndex((app) => app.id === current.appId);
      current.ringSlot = index >= 0 ? index : null;
      current.latestX = event.clientX;
      current.latestY = event.clientY;
      setGhostInitialStyle({
        left: current.originLeft + event.clientX - current.x,
        top: current.originTop + event.clientY - current.y,
        width: current.width,
        height: current.height,
      });
      placeGhost(event.clientX, event.clientY);
      setDraggedId(current.appId);
    }
    placeGhost(event.clientX, event.clientY);
    if (showRing && layout?.center && apps.length > 0) {
      const host = list.getBoundingClientRect();
      const ids = apps.map((app) => app.id);
      const pointer = {
        x: event.clientX - host.left,
        y: event.clientY - host.top,
      };
      const slot = layout.ring && layout.ring.length === ids.length
        ? ringSlotIndexForLayout(layout.ring, layout.center, pointer, current.ringSlot)
        : ringSlotIndex(ids.length, layout.center, pointer, current.ringSlot);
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
  }, [apps, layout, listRef, onDismissMenu, placeGhost, ringRef, showRing]);

  const finishSort = useCallback((event: PointerEvent<HTMLElement>, cancelled = false) => {
    const current = dragRef.current;
    if (!current || event.pointerId !== current.pointerId) return;
    window.clearTimeout(holdTimerRef.current);
    dragRef.current = null;
    setDraggedId(null);
    setGhostInitialStyle(undefined);
    const list = (showRing ? ringRef.current : listRef.current) ?? listRef.current;
    const bounds = list?.getBoundingClientRect();
    const inside = Boolean(
      bounds
      && event.clientX >= bounds.left
      && event.clientX <= bounds.right
      && event.clientY >= bounds.top
      && event.clientY <= bounds.bottom,
    );
    if (list) paintScales(list, inside ? event.clientX : null, showRing && inside ? event.clientY : null, null);
    if (cancelled || !inside || !current.order || current.order.every((id, i) => id === apps[i]?.id)) {
      setDragOrder(null);
      return;
    }
    savingRef.current = true;
    onFeedback(null);
    void invoke<AppEntry[]>("reorder_managed_apps", { appIds: current.order }).then(
      (saved) => setApps(saved),
      (error) => onFeedback(catalogError(error).message),
    ).finally(() => {
      setDragOrder(null);
      savingRef.current = false;
    });
  }, [apps, listRef, onFeedback, ringRef, setApps, showRing]);

  return {
    dragOrder,
    draggedId,
    draggedApp,
    ghostRef,
    ghostInitialStyle,
    startSort,
    moveSort,
    finishSort,
    cancelPendingHold,
    markSuppressClick,
    shouldIgnoreClick,
    isSorting,
    activeDragId,
  };
}
