export const MAGNIFY_MAX = 1.4;
export const MAGNIFY_RANGE = 120;

/** Distance from the pointer to an icon center, in pixels. */
export function iconScale(distance: number): number {
  if (!Number.isFinite(distance) || distance < 0 || distance >= MAGNIFY_RANGE) {
    return 1;
  }
  const ratio = 1 - distance / MAGNIFY_RANGE;
  const curve = ratio * ratio * (3 - 2 * ratio);
  return 1 + (MAGNIFY_MAX - 1) * curve;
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
): number {
  if (!Number.isFinite(pointerDistanceFromCenter) || pointerDistanceFromCenter <= ringQuietRadius(outerRadius)) {
    return 1;
  }
  return iconScale(iconDistanceFromPointer);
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

/** Put the dragged icon on a fixed slot. Other icons keep their previous order. */
export function placeOnRing(ids: readonly string[], draggedId: string, slot: number): string[] {
  const rest = ids.filter((id) => id !== draggedId);
  const index = Math.max(0, Math.min(slot, rest.length));
  const next = rest.slice();
  next.splice(index, 0, draggedId);
  return next;
}
