export type DockView = "dock" | "ball" | "settings" | "ring" | "ringSettings" | "ballSettings";
export type Surface = { left: number; top: number; width: number; height: number };
export type RingPoint = { x: number; y: number };
export type RingSlot = {
  x: number;
  y: number;
  ring: number;
  slotIndex: number;
  ringCount: number;
  radius: number;
};
export type DockMetrics = {
  dockHeight: number;
  ballWrapSize: number;
  centerSize: number;
  ringIcon: number;
  dockIcon: number;
  innerIconRatio: number;
  dockSlotWidth: number;
  dockSlotGap: number;
};
export const DEFAULT_DOCK_METRICS: DockMetrics = {
  dockHeight: 124,
  ballWrapSize: 104,
  centerSize: 72,
  ringIcon: 64,
  dockIcon: 46,
  innerIconRatio: 0.7,
  dockSlotWidth: 60,
  dockSlotGap: 4,
};
export type DockLayout = {
  view: DockView;
  dock: Surface;
  panel: Surface | null;
  ring?: RingSlot[];
  center?: RingPoint | null;
  metrics: DockMetrics;
};

export function isRingView(view: string | undefined): boolean {
  return view === "ring" || view === "ringSettings";
}

export const MAGNIFY_MAX = 1.34;
export const MAGNIFY_EDGE = 1.2;
export const MAGNIFY_RANGE = DEFAULT_DOCK_METRICS.ringIcon / 2;

export type IconHitTarget = {
  x: number;
  y: number;
  hitRadius: number;
};

/** Distance from the pointer to an icon center, in pixels. Returns 1 outside `hitRadius`. */
export function iconScale(distance: number, hitRadius = MAGNIFY_RANGE): number {
  if (
    !Number.isFinite(distance)
    || !Number.isFinite(hitRadius)
    || hitRadius <= 0
    || distance < 0
    || distance > hitRadius
  ) {
    return 1;
  }
  const ratio = 1 - distance / hitRadius;
  const curve = ratio * ratio * (3 - 2 * ratio);
  return MAGNIFY_EDGE + (MAGNIFY_MAX - MAGNIFY_EDGE) * curve;
}

/** Inner part of the ring where moving the pointer should not resize the app icons. */
export function ringQuietRadius(outerRadius: number): number {
  if (!Number.isFinite(outerRadius) || outerRadius <= 0) return 44;
  return Math.max(44, outerRadius * 0.62);
}

/** App-icon scale on the ring. The center well stays at rest size. */
export function scaleAroundRing(
  pointerDistanceFromCenter: number,
  iconDistanceFromPointer: number,
  outerRadius: number,
  hitRadius = DEFAULT_DOCK_METRICS.ringIcon / 2,
): number {
  if (!Number.isFinite(pointerDistanceFromCenter) || pointerDistanceFromCenter <= ringQuietRadius(outerRadius)) {
    return 1;
  }
  return iconScale(iconDistanceFromPointer, hitRadius);
}

/**
 * Returns the unique index of the icon currently under the pointer, or -1 when
 * the pointer sits in the empty gap between icons.
 */
export function findHoveredIconIndex(
  targets: readonly IconHitTarget[],
  pointerX: number | null,
  pointerY: number | null,
  excludedIndex = -1,
): number {
  if (pointerX === null || !Number.isFinite(pointerX)) return -1;
  let bestIndex = -1;
  let bestDistance = Infinity;
  for (let i = 0; i < targets.length; i += 1) {
    if (i === excludedIndex) continue;
    const target = targets[i];
    if (!Number.isFinite(target.hitRadius) || target.hitRadius <= 0) continue;
    const distance = pointerY === null || !Number.isFinite(pointerY)
      ? Math.abs(pointerX - target.x)
      : Math.hypot(pointerX - target.x, pointerY - target.y);
    if (distance <= target.hitRadius && distance < bestDistance) {
      bestDistance = distance;
      bestIndex = i;
    }
  }
  return bestIndex;
}

/** Index where a dragged icon should be inserted among the other icon centers. */
export function insertionIndex(centers: readonly number[], pointerX: number): number {
  const index = centers.findIndex((center) => pointerX < center);
  return index === -1 ? centers.length : index;
}

const RING_START = -Math.PI / 2;

/**
 * Slot under the pointer. Slots start at the top and continue clockwise, matching
 * the native ring. `stick` keeps the previous slot until the pointer is clearly
 * closer to another one, so the boundary does not flicker.
 */
export function ringSlotIndex(
  count: number,
  center: { x: number; y: number },
  pointer: { x: number; y: number },
  stick: number | null = null,
): number {
  if (count <= 1) return 0;
  const turn = Math.PI * 2;
  let relative = Math.atan2(pointer.y - center.y, pointer.x - center.x) - RING_START;
  relative = ((relative % turn) + turn) % turn;
  const exact = relative / (turn / count);
  let slot = Math.round(exact) % count;
  if (stick !== null && stick >= 0 && stick < count && stick !== slot) {
    const distance = (target: number) => {
      const delta = Math.abs(exact - target);
      return Math.min(delta, count - delta);
    };
    if (distance(slot) + 0.22 > distance(stick)) slot = stick;
  }
  return slot;
}

/**
 * Slot under the pointer when icons are distributed across one or two concentric rings.
 * Picks the ring by pointer radius (with small radial hysteresis) and then selects the
 * angular slot within that ring.
 */
export function ringSlotIndexForLayout(
  slots: readonly RingSlot[],
  center: { x: number; y: number },
  pointer: { x: number; y: number },
  stick: number | null = null,
): number {
  if (slots.length <= 1) return 0;
  const groups: { ring: number; offset: number; count: number; radius: number }[] = [];
  for (let i = 0; i < slots.length; i += 1) {
    const slot = slots[i];
    const last = groups[groups.length - 1];
    if (last && last.ring === slot.ring) {
      last.count += 1;
    } else {
      groups.push({ ring: slot.ring, offset: i, count: 1, radius: slot.radius });
    }
  }
  if (groups.length <= 1) {
    return ringSlotIndex(slots.length, center, pointer, stick);
  }

  const pointerRadius = Math.hypot(pointer.x - center.x, pointer.y - center.y);
  let target = groups[0];
  let bestDelta = Math.abs(pointerRadius - target.radius);
  for (let i = 1; i < groups.length; i += 1) {
    const delta = Math.abs(pointerRadius - groups[i].radius);
    if (delta < bestDelta) {
      bestDelta = delta;
      target = groups[i];
    }
  }

  if (stick !== null && stick >= 0 && stick < slots.length) {
    const stickRing = slots[stick].ring;
    const stickGroup = groups.find((group) => group.ring === stickRing);
    if (stickGroup && stickGroup !== target) {
      const mid = (stickGroup.radius + target.radius) / 2;
      const radialMargin = Math.min(10, Math.abs(stickGroup.radius - target.radius) * 0.14);
      if (Math.abs(pointerRadius - mid) < radialMargin) {
        target = stickGroup;
      }
    }
  }

  const stickLocal = stick !== null && stick >= target.offset && stick < target.offset + target.count
    ? stick - target.offset
    : null;
  return target.offset + ringSlotIndex(target.count, center, pointer, stickLocal);
}

/** Put the dragged icon on a fixed slot. Other icons keep their previous order. */
export function placeOnRing(ids: readonly string[], draggedId: string, slot: number): string[] {
  const rest = ids.filter((id) => id !== draggedId);
  const index = Math.max(0, Math.min(slot, rest.length));
  const next = rest.slice();
  next.splice(index, 0, draggedId);
  return next;
}

/**
 * Relative offsets `(x0, y0)` at start and `(x1, y1)` at mid-arc so each ring slot
 * blooms outward from the center along a gentle ~18 deg spiral before settling at `(0, 0)`.
 */
export function ringBloomOffsets(
  point: RingPoint,
  center: RingPoint,
  swirlRad = -Math.PI / 10,
): { x0: number; y0: number; x1: number; y1: number } {
  const dx = point.x - center.x;
  const dy = point.y - center.y;
  if (dx === 0 && dy === 0) {
    return { x0: 0, y0: 0, x1: 0, y1: 0 };
  }
  const cos0 = Math.cos(swirlRad);
  const sin0 = Math.sin(swirlRad);
  const startX = center.x + (dx * cos0 - dy * sin0) * 0.14;
  const startY = center.y + (dx * sin0 + dy * cos0) * 0.14;

  const midAngle = swirlRad * 0.42;
  const cos1 = Math.cos(midAngle);
  const sin1 = Math.sin(midAngle);
  const midX = center.x + (dx * cos1 - dy * sin1) * 0.74;
  const midY = center.y + (dx * sin1 + dy * cos1) * 0.74;

  return {
    x0: startX - point.x,
    y0: startY - point.y,
    x1: midX - point.x,
    y1: midY - point.y,
  };
}
