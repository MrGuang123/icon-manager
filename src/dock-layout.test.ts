import assert from "node:assert/strict";
import { iconScale, insertionIndex, MAGNIFY_MAX, placeOnRing, ringQuietRadius, ringSlotIndex, scaleAroundRing } from "./dock-layout.ts";

assert.equal(iconScale(0), MAGNIFY_MAX);
assert.ok(iconScale(12) > iconScale(70));
assert.ok(iconScale(70) > 1);
assert.equal(iconScale(MAGNIFY_MAX * 1000), 1);
assert.equal(iconScale(Number.NaN), 1);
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
assert.equal(scaleAroundRing(0, 90, 100), 1);
assert.equal(scaleAroundRing(30, 70, 100), 1);
assert.equal(scaleAroundRing(100, 0, 100), MAGNIFY_MAX);
assert.ok(scaleAroundRing(100, 40, 100) > 1);
assert.ok(scaleAroundRing(100, 40, 100) < MAGNIFY_MAX);

console.log("dock-layout tests passed");
