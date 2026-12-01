import assert from "node:assert/strict";
import {
  currentGlyphSlot,
  glyphDeparture,
  GLYPH_FADE_MS,
  GLYPH_LIFETIME_MS,
  makeOrbitTrack,
  MAX_ORBIT_GLYPHS,
  ORBIT_IDLE_FADE_MS,
  ORBIT_IDLE_MS,
  pointOnOrbit,
  pushOrbitGlyph,
  startIdleRetirement,
  visibleGlyphs,
  type OrbitGlyph,
} from "./key-orbit-layout.ts";

const layout = {
  centerX: 90,
  centerY: 60,
  radiusX: 76,
  radiusY: 46,
  visibleSlots: MAX_ORBIT_GLYPHS,
};
const track = makeOrbitTrack(layout);
const slots = Array.from({ length: MAX_ORBIT_GLYPHS }, (_, index) => pointOnOrbit(track, index));
assert.equal(slots[0].x, 107.742);
assert.equal(slots[0].y, 104.643);
assert.ok(slots[0].depth > 0.97);
assert.ok(slots[1].x < layout.centerX && slots[1].y > slots[0].y);
assert.ok(slots[11].depth < -0.99);
assert.ok(Math.abs(slots[11].y - 20.44) < 0.02);
assert.ok(slots[15].x > 160 && slots[15].y < layout.centerY);
const distances = slots.slice(1).map((point, i) => Math.hypot(point.x - slots[i].x, point.y - slots[i].y));
assert.ok(Math.max(...distances) / Math.min(...distances) < 1.04);
assert.ok(track.frontPath.startsWith("M166 60 ") && track.frontPath.endsWith("L14 60"));
assert.ok(track.frontPath.includes("L90 106 "));
assert.ok(track.rearPath.startsWith("M14 60 ") && track.rearPath.endsWith("L166 60"));
assert.ok(track.rearPath.includes("L90 20.44 "));
assert.ok(track.wakePath.startsWith(`M${slots[0].x} ${slots[0].y} `) && track.wakePath.endsWith("L14 60"));
assert.ok(track.wakePath.includes("L90 106 "));
const smallerTrack = makeOrbitTrack({ ...layout, radiusX: 38 });
assert.equal(pointOnOrbit(smallerTrack, 0).x, 98.871);

const departing = pointOnOrbit(track, 15, 0.5);
const departed = pointOnOrbit(track, 15, 1);
assert.ok(departing.y > slots[15].y && departing.y < departed.y);
assert.ok(departing.x > slots[15].x);
assert.ok(departed.x > slots[0].x && departed.x < departing.x);
assert.ok(departed.y < slots[0].y);
assert.deepEqual(pointOnOrbit(track, 15, 2), departed);
assert.deepEqual(pointOnOrbit(track, 15, -1), slots[15]);

let glyphs: OrbitGlyph[] = [];
for (let id = 1; id <= 16; id += 1) {
  glyphs = pushOrbitGlyph(glyphs, id, "A", 45 * id, 16, false);
}
assert.equal(glyphs.length, 16);
assert.deepEqual(glyphs.map((item) => item.id), Array.from({ length: 16 }, (_, i) => 16 - i));
glyphs = pushOrbitGlyph(glyphs, 17, "⌘", 45 * 17, 16, false);
assert.equal(glyphs.length, 16);
assert.equal(glyphs[0].glyph, "⌘");
assert.equal(glyphs[15].id, 2);
assert.equal(visibleGlyphs(glyphs, 90 + GLYPH_LIFETIME_MS - 1).length, 16);
assert.equal(visibleGlyphs(glyphs, 90 + GLYPH_LIFETIME_MS).length, 15);
assert.equal(visibleGlyphs(glyphs, 45 * 17 + GLYPH_LIFETIME_MS).length, 0);

const first = pushOrbitGlyph([], 1, "C", 0, 16, false);
const next = pushOrbitGlyph(first, 2, "C", 30, 16, false);
const current = currentGlyphSlot(next[1], 55);
assert.ok(current > 0 && current < 1);
const latest = pushOrbitGlyph(next, 3, "#", 55, 16, false);
assert.equal(currentGlyphSlot(latest[2], 55), current);
assert.equal(currentGlyphSlot(latest[2], 205), 2);
assert.equal(currentGlyphSlot(latest[2], 605), 2);
assert.equal(pushOrbitGlyph(latest, 4, "?", 100, 1, false).length, 1);
assert.equal(pushOrbitGlyph(latest, 4, "?", 100, 0, false).length, 0);
assert.equal(currentGlyphSlot(pushOrbitGlyph(first, 2, "#", 80, 16, true)[1], 80), 1);

const buffered = pushOrbitGlyph([], 1, "@", 120, 16, false, 0);
assert.equal(visibleGlyphs(buffered, GLYPH_LIFETIME_MS - 1).length, 1);
assert.equal(visibleGlyphs(buffered, GLYPH_LIFETIME_MS).length, 0);
assert.equal(glyphDeparture(buffered[0], GLYPH_LIFETIME_MS - GLYPH_FADE_MS - 1), 0);
assert.equal(glyphDeparture(buffered[0], GLYPH_LIFETIME_MS - GLYPH_FADE_MS / 2), 0.5);
assert.equal(glyphDeparture(buffered[0], GLYPH_LIFETIME_MS), 1);

const waiting = pushOrbitGlyph(buffered, 2, "#", 800, 16, false);
const idleAt = 800 + ORBIT_IDLE_MS;
const retiring = startIdleRetirement(waiting, idleAt);
assert.equal(retiring[0].fadeAt, idleAt);
assert.equal(retiring[0].expiresAt, idleAt + ORBIT_IDLE_FADE_MS);
assert.equal(glyphDeparture(retiring[0], idleAt + ORBIT_IDLE_FADE_MS / 2), 0.5);
assert.equal(retiring[1].fadeAt, waiting[1].fadeAt);
assert.equal(retiring[1].expiresAt, waiting[1].expiresAt);
assert.equal(glyphDeparture(retiring[1], idleAt), glyphDeparture(waiting[1], idleAt));
assert.equal(visibleGlyphs(retiring, idleAt + ORBIT_IDLE_FADE_MS - 1).length, 1);
assert.equal(visibleGlyphs(retiring, idleAt + ORBIT_IDLE_FADE_MS).length, 0);

const resumed = pushOrbitGlyph(retiring, 3, "/", idleAt + 100, 16, false);
assert.equal(resumed[0].expiresAt, idleAt + 100 + GLYPH_LIFETIME_MS);
assert.equal(resumed[1].fadeAt, retiring[0].fadeAt);
assert.equal(resumed[1].expiresAt, retiring[0].expiresAt);
assert.deepEqual(startIdleRetirement(retiring, idleAt + ORBIT_IDLE_MS), retiring);

console.log("key-orbit-layout tests passed");
