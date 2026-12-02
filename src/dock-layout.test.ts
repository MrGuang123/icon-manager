import assert from "node:assert/strict";
import {
  findHoveredIconIndex,
  iconScale,
  insertionIndex,
  MAGNIFY_EDGE,
  MAGNIFY_MAX,
  MAGNIFY_RANGE,
  placeOnRing,
  ringBloomOffsets,
  ringQuietRadius,
  ringSlotIndex,
  ringSlotIndexForLayout,
  scaleAroundRing,
  type RingSlot,
} from "./dock-layout.ts";

assert.equal(iconScale(0), MAGNIFY_MAX);
assert.equal(iconScale(MAGNIFY_RANGE), MAGNIFY_EDGE);
assert.ok(iconScale(8) > iconScale(24));
assert.ok(iconScale(24) > MAGNIFY_EDGE);
assert.equal(iconScale(MAGNIFY_RANGE + 0.5), 1);
assert.equal(iconScale(MAGNIFY_MAX * 1000), 1);
assert.equal(iconScale(Number.NaN), 1);

// Gap between icons returns -1, and hitting an icon picks only that single target.
const ringTargets = [
  { x: 100, y: 100, hitRadius: 32 },
  { x: 184, y: 100, hitRadius: 32 },
];
assert.equal(findHoveredIconIndex(ringTargets, 142, 100), -1);
assert.equal(findHoveredIconIndex(ringTargets, 72, 72), -1); // corner outside 32px circle
assert.equal(findHoveredIconIndex(ringTargets, 118, 100), 0);
assert.equal(findHoveredIconIndex(ringTargets, 118, 100, 0), -1); // excluded dragged icon

const barTargets = [
  { x: 30, y: 60, hitRadius: 23 },
  { x: 94, y: 60, hitRadius: 23 },
];
assert.equal(findHoveredIconIndex(barTargets, 62, null), -1);
assert.equal(findHoveredIconIndex(barTargets, 94, null), 1);
assert.equal(insertionIndex([20, 60, 100], 59), 1);
assert.equal(insertionIndex([20, 60, 100], 4), 0);
assert.equal(insertionIndex([20, 60, 100], 140), 3);

const center = { x: 200, y: 200 };
const ids = ["a", "b", "c", "d", "e", "f"];
assert.equal(ringSlotIndex(ids.length, center, { x: 200, y: 80 }), 0);
assert.equal(ringSlotIndex(ids.length, center, { x: 320, y: 200 }, null), 2);
assert.deepEqual(placeOnRing(ids, "b", 0), ["b", "a", "c", "d", "e", "f"]);
assert.deepEqual(placeOnRing(ids, "b", 1), ["a", "b", "c", "d", "e", "f"]);

const boundary = { x: 300, y: 200 };
const stayed = ringSlotIndex(ids.length, center, boundary, 1);
assert.equal(stayed, 1);
const again = placeOnRing(ids, "c", stayed);
assert.deepEqual(again, placeOnRing(ids, "c", ringSlotIndex(ids.length, center, boundary, stayed)));

assert.ok(ringQuietRadius(100) > 44);
assert.ok(ringQuietRadius(100) < 80);
assert.equal(scaleAroundRing(0, 10, 100), 1);
assert.equal(scaleAroundRing(30, 10, 100), 1);
assert.equal(scaleAroundRing(100, 0, 100), MAGNIFY_MAX);
assert.ok(scaleAroundRing(100, 16, 100) > MAGNIFY_EDGE);
assert.ok(scaleAroundRing(100, 16, 100) < MAGNIFY_MAX);
assert.equal(scaleAroundRing(100, 40, 100), 1);

// Two concentric rings: 12 outer slots (r=180) + 6 inner slots (r=100)
const makeRingSlots = (outerCount: number, outerR: number, innerCount: number, innerR: number): RingSlot[] => {
  const slots: RingSlot[] = [];
  for (let i = 0; i < outerCount; i += 1) {
    const a = -Math.PI / 2 + (Math.PI * 2 * i) / outerCount;
    slots.push({ x: center.x + outerR * Math.cos(a), y: center.y + outerR * Math.sin(a), ring: 0, slotIndex: i, ringCount: outerCount, radius: outerR });
  }
  for (let i = 0; i < innerCount; i += 1) {
    const a = -Math.PI / 2 + (Math.PI * 2 * i) / innerCount;
    slots.push({ x: center.x + innerR * Math.cos(a), y: center.y + innerR * Math.sin(a), ring: 1, slotIndex: i, ringCount: innerCount, radius: innerR });
  }
  return slots;
};

const twoRings = makeRingSlots(12, 180, 6, 100);
// Top of outer ring -> index 0
assert.equal(ringSlotIndexForLayout(twoRings, center, { x: 200, y: 20 }), 0);
// Top of inner ring -> index 12 (ring 1, slot 0)
assert.equal(ringSlotIndexForLayout(twoRings, center, { x: 200, y: 100 }), 12);
// Bottom of inner ring -> index 15 (ring 1, slot 3)
assert.equal(ringSlotIndexForLayout(twoRings, center, { x: 200, y: 300 }), 15);
// Right side of inner ring (angle 0 -> slot 1.5 -> rounds to 2; 60deg -> slot 1)
assert.equal(
  ringSlotIndexForLayout(twoRings, center, {
    x: center.x + 100 * Math.cos(-Math.PI / 2 + Math.PI / 3),
    y: center.y + 100 * Math.sin(-Math.PI / 2 + Math.PI / 3),
  }),
  13,
);
// Radial hysteresis near midpoint (r=140): sticking on inner ring keeps inner ring
assert.equal(ringSlotIndexForLayout(twoRings, center, { x: 200, y: 58 }, 12), 12);
// Crossing well into outer ring switches cleanly to outer ring
assert.equal(ringSlotIndexForLayout(twoRings, center, { x: 200, y: 25 }, 12), 0);

// Ring bloom offsets pull icons near center with a gentle spiral and settle to (0, 0)
const bloom = ringBloomOffsets({ x: 200, y: 80 }, center);
assert.ok(bloom.y0 > 80); // pulled downward toward center (y=200) from top slot (y=80)
assert.ok(Math.abs(bloom.x0) > 1); // tangential swirl offset
assert.ok(Math.hypot(bloom.x1, bloom.y1) < Math.hypot(bloom.x0, bloom.y0));
assert.deepEqual(ringBloomOffsets(center, center), { x0: 0, y0: 0, x1: 0, y1: 0 });

console.log("dock-layout tests passed");
