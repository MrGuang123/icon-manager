import assert from "node:assert/strict";
import {
  computeMistOpacity,
  currentGlyphDistance,
  glyphDeparture,
  glyphHalfSpan,
  glyphMotionTrail,
  glyphPairStep,
  FUNCTION_KEY_GLYPHS,
  ACTION_GLYPHS,
  GLYPH_FADE_MS,
  GLYPH_LIFETIME_MS,
  makeOrbitTrack,
  maxOrbitArcDistance,
  MAX_ORBIT_GLYPHS,
  MIST_FADE_MS,
  ORBIT_IDLE_FADE_MS,
  ORBIT_IDLE_MS,
  orbitArcSegmentPath,
  orbitTimings,
  pointOnOrbit,
  pointOnOrbitAtDistance,
  pushOrbitGlyph,
  REPEAT_COMBINE_WINDOW_MS,
  resumeMistStart,
  splitComboGlyph,
  startIdleRetirement,
  trimGlyphsToTrack,
  visibleGlyphs,
  type OrbitGlyph,
} from "./key-orbit-layout.ts";
import { getKeyOrbitTheme, KEY_ORBIT_THEMES } from "./key-orbit-themes.ts";
import {
  AMBIENT_STAR_COUNT,
  MAX_SPARK_STARS,
  pruneExpiredSparks,
  sampleOrbitStars,
  SPARK_MAX_LIFE_MS,
  SPARKS_PER_KEY,
  spawnKeySparks,
  type SparkStar,
} from "./key-orbit-stars.ts";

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
const stepCC = glyphPairStep("C", "C");
const current = currentGlyphDistance(next[1], 55);
assert.ok(current > 0 && current < stepCC);
const latest = pushOrbitGlyph(next, 3, "#", 55, 16, false);
assert.ok(Math.abs(currentGlyphDistance(latest[2], 55) - current) < 1e-12);
assert.equal(currentGlyphDistance(latest[2], 205), stepCC + glyphPairStep("#", "C"));
assert.equal(currentGlyphDistance(latest[2], 605), stepCC + glyphPairStep("#", "C"));
assert.equal(pushOrbitGlyph(latest, 4, "?", 100, 1, false).length, 1);
assert.equal(pushOrbitGlyph(latest, 4, "?", 100, 0, false).length, 0);
assert.equal(currentGlyphDistance(pushOrbitGlyph(first, 2, "#", 80, 16, true)[1], 80), glyphPairStep("#", "C"));

// Variable arc spacing on the compact 76x46 track prevents halo/glyph overlap.
const maxArc = maxOrbitArcDistance(track);
const modPair = pushOrbitGlyph(
  pushOrbitGlyph([], 1, "⇧", 0, 16, false, 0, maxArc),
  2,
  "⌘",
  50,
  16,
  false,
  50,
  maxArc,
);
const pModNew = pointOnOrbitAtDistance(track, modPair[0].distance);
const pModOld = pointOnOrbitAtDistance(track, modPair[1].distance);
assert.ok(Math.hypot(pModNew.x - pModOld.x, pModNew.y - pModOld.y) >= 42);

const modAndLetter = pushOrbitGlyph(
  pushOrbitGlyph([], 1, "⌘", 0, 16, false, 0, maxArc),
  2,
  "A",
  50,
  16,
  false,
  50,
  maxArc,
);
const pLetter = pointOnOrbitAtDistance(track, modAndLetter[0].distance);
const pMod = pointOnOrbitAtDistance(track, modAndLetter[1].distance);
assert.ok(Math.hypot(pLetter.x - pMod.x, pLetter.y - pMod.y) >= 32);

const letterPair = pushOrbitGlyph(
  pushOrbitGlyph([], 1, "A", 0, 16, false, 0, maxArc),
  2,
  "B",
  50,
  16,
  false,
  50,
  maxArc,
);
const pB = pointOnOrbitAtDistance(track, letterPair[0].distance);
const pA = pointOnOrbitAtDistance(track, letterPair[1].distance);
assert.ok(Math.hypot(pB.x - pA.x, pB.y - pA.y) >= 22);

let bounded: OrbitGlyph[] = [];
for (let i = 1; i <= 20; i += 1) {
  bounded = pushOrbitGlyph(bounded, i, i % 3 === 0 ? "⌘" : "A", i * 40, 16, false, i * 40, maxArc);
}
assert.ok(bounded.length < 16);
assert.ok(bounded.every((item) => item.distance <= maxArc));
assert.equal(trimGlyphsToTrack(bounded, 4, 50).filter((item) => item.distance <= 50).length, trimGlyphsToTrack(bounded, 4, 50).length);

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

// Mist opacity clamps negative rAF deltas and resumes smoothly mid-fade-out.
assert.equal(computeMistOpacity(1000, 1005, 3005), 0);
assert.equal(computeMistOpacity(1000, 1000, 3000), 0);
assert.equal(computeMistOpacity(1000 + MIST_FADE_MS / 2, 1000, 3000), 0.5);
assert.equal(computeMistOpacity(1000 + MIST_FADE_MS, 1000, 3000), 1);
assert.equal(computeMistOpacity(3000 + MIST_FADE_MS / 2, 1000, 3000), 0.5);
assert.equal(computeMistOpacity(3000 + MIST_FADE_MS, 1000, 3000), 0);

const midFadeNow = 3000 + MIST_FADE_MS / 2;
const resumedStart = resumeMistStart(midFadeNow, 1000, 3000);
const nextEndsAt = midFadeNow + GLYPH_LIFETIME_MS;
assert.ok(Math.abs(computeMistOpacity(midFadeNow, resumedStart, nextEndsAt) - 0.5) < 1e-9);
assert.equal(computeMistOpacity(midFadeNow + MIST_FADE_MS / 2, resumedStart, nextEndsAt), 1);
assert.equal(resumeMistStart(3000 + MIST_FADE_MS + 10, 1000, 3000), 3000 + MIST_FADE_MS + 10);

// Motion trail renders only during movement/retirement and is null at rest.
assert.equal(orbitArcSegmentPath(track, 10, 12), null);
const movedPair = pushOrbitGlyph(
  pushOrbitGlyph([], 1, "A", 0, 16, false, 0, maxArc),
  2,
  "⌘",
  200,
  16,
  false,
  200,
  maxArc,
);
const movingTrail = glyphMotionTrail(track, movedPair[1], 235, 0);
assert.ok(movingTrail !== null);
assert.ok(movingTrail.path.startsWith("M") && movingTrail.path.includes(" L"));
assert.ok(movingTrail.opacity > 0);
assert.ok(Math.hypot(movingTrail.endX - movingTrail.startX, movingTrail.endY - movingTrail.startY) > 2);
assert.equal(glyphMotionTrail(track, movedPair[1], 400, 0), null);

const glidingTrail = glyphMotionTrail(track, movedPair[1], 400, 0.5);
assert.ok(glidingTrail !== null && glidingTrail.opacity > 0);

const fnPair = pushOrbitGlyph(
  pushOrbitGlyph([], 1, "F12", 0, 16, false, 0, maxArc),
  2,
  "↖",
  50,
  16,
  false,
  50,
  maxArc,
);
assert.ok(FUNCTION_KEY_GLYPHS.has("F1") && FUNCTION_KEY_GLYPHS.has("F12"));
for (const sym of ["↖", "↘", "⇞", "⇟", "F1", "F12"]) {
  assert.ok(ACTION_GLYPHS.has(sym));
}
assert.ok(fnPair[1].distance >= 40);

// Theme presets expose all 5 distinct palettes and fall back safely to gold.
assert.deepEqual(
  KEY_ORBIT_THEMES.map((preset) => preset.id),
  ["gold", "jade", "frost", "crimson", "aurora"],
);
assert.equal(getKeyOrbitTheme(undefined).id, "gold");
assert.equal(getKeyOrbitTheme("unknown").id, "gold");
for (const preset of KEY_ORBIT_THEMES) {
  assert.equal(getKeyOrbitTheme(preset.id), preset);
  for (const palette of [preset.text, preset.modifier]) {
    for (const stop of [palette.highlight, palette.ink, palette.base, palette.halo]) {
      for (const rgb of stop) {
        assert.equal(rgb.length, 3);
        assert.ok(rgb.every((channel) => Number.isInteger(channel) && channel >= 0 && channel <= 255));
      }
    }
  }
  assert.ok(preset.mistFront.tint.startsWith("#"));
  assert.ok(preset.trailText.head.startsWith("#"));
  assert.ok(preset.preview.textGradient.includes("linear-gradient"));
}

// Repeat-key combination respects off/on toggle, 600ms window, fade cutoff, and skips lock/ime.
let repeatedOff = pushOrbitGlyph([], 1, "A", 100, 16, false, 100, maxArc, {
  combineRepeats: false,
});
repeatedOff = pushOrbitGlyph(repeatedOff, 2, "A", 250, 16, false, 250, maxArc, {
  combineRepeats: false,
});
assert.equal(repeatedOff.length, 2);
assert.equal(repeatedOff[0].count, 1);

let repeatedOn = pushOrbitGlyph([], 1, "A", 100, 16, false, 100, maxArc, {
  combineRepeats: true,
});
repeatedOn = pushOrbitGlyph(repeatedOn, 2, "A", 400, 16, false, 400, maxArc, {
  combineRepeats: true,
});
assert.equal(repeatedOn.length, 1);
assert.equal(repeatedOn[0].id, 1);
assert.equal(repeatedOn[0].count, 2);
assert.equal(repeatedOn[0].countUpdatedAt, 400);

repeatedOn = pushOrbitGlyph(
  repeatedOn,
  3,
  "A",
  400 + REPEAT_COMBINE_WINDOW_MS - 50,
  16,
  false,
  400 + REPEAT_COMBINE_WINDOW_MS - 50,
  maxArc,
  { combineRepeats: true },
);
assert.equal(repeatedOn.length, 1);
assert.equal(repeatedOn[0].count, 3);

// Exceeding 600ms starts a fresh entry instead of combining.
const afterWindow = pushOrbitGlyph(
  repeatedOn,
  4,
  "A",
  400 + REPEAT_COMBINE_WINDOW_MS - 50 + REPEAT_COMBINE_WINDOW_MS + 10,
  16,
  false,
  400 + REPEAT_COMBINE_WINDOW_MS - 50 + REPEAT_COMBINE_WINDOW_MS + 10,
  maxArc,
  { combineRepeats: true },
);
assert.equal(afterWindow.length, 2);
assert.equal(afterWindow[0].id, 4);
assert.equal(afterWindow[0].count, 1);

// Retired glyphs never combine even if pushed within 600ms.
const retiredHead = startIdleRetirement(
  pushOrbitGlyph([], 10, "B", 100, 16, false, 100, maxArc, { combineRepeats: true }),
  200,
);
const afterRetired = pushOrbitGlyph(retiredHead, 11, "B", 220, 16, false, 220, maxArc, {
  combineRepeats: true,
});
assert.equal(afterRetired.length, 2);
assert.equal(afterRetired[0].id, 11);

// Lock and IME badges are never combined.
let lockTrail = pushOrbitGlyph([], 20, "__LOCK__", 100, 16, false, 100, maxArc, {
  kind: "lock",
  combineRepeats: true,
});
lockTrail = pushOrbitGlyph(lockTrail, 21, "__LOCK__", 200, 16, false, 200, maxArc, {
  kind: "lock",
  combineRepeats: true,
});
assert.equal(lockTrail.length, 2);

let imeTrail = pushOrbitGlyph([], 30, "中", 100, 16, false, 100, maxArc, {
  kind: "ime",
  combineRepeats: true,
});
imeTrail = pushOrbitGlyph(imeTrail, 31, "中", 200, 16, false, 200, maxArc, {
  kind: "ime",
  combineRepeats: true,
});
assert.equal(imeTrail.length, 2);

// Combo splitting, scaled spans, and variable lifetime timings behave consistently.
assert.deepEqual(splitComboGlyph("⇧⌘A"), { modifiers: ["⇧", "⌘"], key: "A" });
assert.ok(glyphHalfSpan("⇧⌘A", 1, "combo") > glyphHalfSpan("A", 1, "normal"));
assert.ok(glyphHalfSpan("A", 1.2) > glyphHalfSpan("A", 1));
assert.equal(orbitTimings(1500).lifetimeMs, 1500);
assert.equal(orbitTimings(3000).lifetimeMs, 3000);

// Option C stardust: ambient stars split across front/rear layers when visible, 0 when faded out.
const ambientActive = sampleOrbitStars(track, layout, [], 500, 1);
assert.equal(ambientActive.length, AMBIENT_STAR_COUNT);
assert.ok(ambientActive.some((star) => star.rear));
assert.ok(ambientActive.some((star) => !star.rear));
assert.equal(sampleOrbitStars(track, layout, [], 500, 0).length, 0);

// Key-triggered sparks spawn SPARKS_PER_KEY per hit, respect MAX_SPARK_STARS cap, drift, and expire.
let sparks: SparkStar[] = [];
for (let burst = 1; burst <= 15; burst += 1) {
  sparks = spawnKeySparks(sparks, track, burst * 20, burst === 15, 1, burst);
  assert.ok(sparks.length <= MAX_SPARK_STARS);
}
assert.equal(sparks.length, MAX_SPARK_STARS);
const singleBurst = spawnKeySparks([], track, 1000, true, 1, 1);
assert.equal(singleBurst.length, SPARKS_PER_KEY);
assert.ok(singleBurst.every((spark) => spark.modifier));
const sparkEarly = sampleOrbitStars(track, layout, singleBurst, 1050, 0);
const sparkLater = sampleOrbitStars(track, layout, singleBurst, 1450, 0);
assert.equal(sparkEarly.length, SPARKS_PER_KEY);
assert.equal(sparkLater.length, SPARKS_PER_KEY);
assert.ok(
  Math.hypot(sparkLater[0].x - sparkEarly[0].x, sparkLater[0].y - sparkEarly[0].y) > 0.5,
);
assert.equal(pruneExpiredSparks(singleBurst, 1000 + SPARK_MAX_LIFE_MS).length, 0);
assert.equal(sampleOrbitStars(track, layout, singleBurst, 1000 + SPARK_MAX_LIFE_MS, 0).length, 0);

console.log("key-orbit-layout tests passed");
