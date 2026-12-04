import type { KeyOrbitGlyphKind, KeyOrbitTheme } from "./types/models";

export type GlyphKind = KeyOrbitGlyphKind;

export type KeyOrbitLayout = {
  centerX: number;
  centerY: number;
  radiusX: number;
  radiusY: number;
  visibleSlots: number;
  focusRingActive?: boolean;
  theme?: KeyOrbitTheme;
  fontScale?: number;
  lifetimeMs?: number;
  combineRepeats?: boolean;
};

export type OrbitTimings = {
  lifetimeMs: number;
  fadeMs: number;
  idleMs: number;
  idleFadeMs: number;
};

export type OrbitTrail = {
  id: number;
  path: string;
  startX: number;
  startY: number;
  endX: number;
  endY: number;
  opacity: number;
  rear: boolean;
  modifier: boolean;
};

type Point = { x: number; y: number; depth: number };
type TrackSample = Point & { distance: number };
export type OrbitTrack = {
  samples: TrackSample[];
  length: number;
  slots: number;
  frontPath: string;
  rearPath: string;
  wakePath: string;
};

export type OrbitGlyph = {
  id: number;
  glyph: string;
  kind?: GlyphKind;
  count?: number;
  countUpdatedAt?: number;
  bornAt: number;
  fadeAt: number;
  expiresAt: number;
  fromDistance: number;
  distance: number;
  movedAt: number;
};

export const MAX_ORBIT_GLYPHS = 16;
export const REPEAT_COMBINE_WINDOW_MS = 600;
export const GLYPH_LIFETIME_MS = 2000;
export const GLYPH_FADE_MS = 480;
export const ORBIT_IDLE_MS = 1000;
export const ORBIT_IDLE_FADE_MS = 680;
export const MIST_FADE_MS = 180;

export function orbitTimings(lifetimeMs = GLYPH_LIFETIME_MS): OrbitTimings {
  const safeLifetime = Math.max(800, lifetimeMs);
  return {
    lifetimeMs: safeLifetime,
    fadeMs: Math.round((safeLifetime * GLYPH_FADE_MS) / GLYPH_LIFETIME_MS),
    idleMs: Math.round((safeLifetime * ORBIT_IDLE_MS) / GLYPH_LIFETIME_MS),
    idleFadeMs: Math.round((safeLifetime * ORBIT_IDLE_FADE_MS) / GLYPH_LIFETIME_MS),
  };
}
export const MODIFIER_GLYPHS = new Set(["⌘", "⇧", "⌥", "⌃", "⇪"]);
export const FUNCTION_KEY_GLYPHS = new Set([
  "F1",
  "F2",
  "F3",
  "F4",
  "F5",
  "F6",
  "F7",
  "F8",
  "F9",
  "F10",
  "F11",
  "F12",
]);
export const ACTION_GLYPHS = new Set([
  "␣",
  "⏎",
  "⌫",
  "⇥",
  "⎋",
  "⌦",
  "↖",
  "↘",
  "⇞",
  "⇟",
  "←",
  "→",
  "↑",
  "↓",
  ...FUNCTION_KEY_GLYPHS,
]);
export const SPECIAL_GLYPHS = new Set([...MODIFIER_GLYPHS, ...ACTION_GLYPHS]);

const NORMAL_HALF_SPAN = 10.5;
const ACTION_HALF_SPAN = 16.5;
const MODIFIER_HALF_SPAN = 21.5;
const LOCK_HALF_SPAN = 18;
const IME_HALF_SPAN = 17;
const GLYPH_GAP = 3.0;
const PUSH_DURATION_MS = 130;
const ARC_FRACTION = 0.75;
const DEPARTURE_FRACTION = 0.11;
const TRACK_SEGMENTS = 160;
const QUARTER_SEGMENTS = TRACK_SEGMENTS / 4;
const ENTRY_INDEX = TRACK_SEGMENTS - 6;

export function inferGlyphKind(glyph: string, kind?: GlyphKind): GlyphKind {
  if (kind) return kind;
  if (glyph === "__LOCK__") return "lock";
  if (MODIFIER_GLYPHS.has(glyph)) return "modifier";
  if (ACTION_GLYPHS.has(glyph)) return "action";
  return "normal";
}

export function splitComboGlyph(glyph: string): { modifiers: string[]; key: string } {
  const chars = Array.from(glyph);
  const modifiers: string[] = [];
  let index = 0;
  while (index < chars.length - 1 && MODIFIER_GLYPHS.has(chars[index])) {
    modifiers.push(chars[index]);
    index += 1;
  }
  return {
    modifiers,
    key: chars.slice(index).join(""),
  };
}

export function glyphHalfSpan(glyph: string, fontScale = 1, kind?: GlyphKind, count = 1): number {
  const effectiveKind = inferGlyphKind(glyph, kind);
  let base: number;
  if (effectiveKind === "lock") {
    base = LOCK_HALF_SPAN;
  } else if (effectiveKind === "ime") {
    base = IME_HALF_SPAN;
  } else if (effectiveKind === "combo") {
    const { modifiers, key } = splitComboGlyph(glyph);
    const modWidth = modifiers.length * 12;
    const keyWidth = key.length >= 3 ? 28 : key.length === 2 ? 20 : 14;
    base = Math.max(24, Math.min(54, Math.ceil((modWidth + keyWidth + 18) / 2)));
  } else if (MODIFIER_GLYPHS.has(glyph)) {
    base = MODIFIER_HALF_SPAN;
  } else if (FUNCTION_KEY_GLYPHS.has(glyph)) {
    base = glyph.length >= 3 ? 24 : 19;
  } else if (ACTION_GLYPHS.has(glyph)) {
    base = ACTION_HALF_SPAN;
  } else {
    base = NORMAL_HALF_SPAN;
  }
  const badgeExtra = count > 1 ? (count >= 10 ? 14 : 11) : 0;
  return (base + badgeExtra) * fontScale;
}

type GlyphSpanInput = string | Pick<OrbitGlyph, "glyph" | "kind" | "count">;

function unwrapGlyphSpan(input: GlyphSpanInput): { glyph: string; kind?: GlyphKind; count: number } {
  if (typeof input === "string") {
    return { glyph: input, count: 1 };
  }
  return { glyph: input.glyph, kind: input.kind, count: input.count ?? 1 };
}

export function glyphPairStep(
  newerGlyph: GlyphSpanInput,
  olderGlyph: GlyphSpanInput,
  fontScale = 1,
): number {
  const newer = unwrapGlyphSpan(newerGlyph);
  const older = unwrapGlyphSpan(olderGlyph);
  return (
    glyphHalfSpan(newer.glyph, fontScale, newer.kind, newer.count) +
    glyphHalfSpan(older.glyph, fontScale, older.kind, older.count) +
    GLYPH_GAP * fontScale
  );
}

export function maxOrbitArcDistance(track: OrbitTrack): number {
  return track.length * ARC_FRACTION;
}

function orbitPath(points: Point[]): string {
  return "M" + points.map(({ x, y }) => `${x} ${y}`).join(" L");
}

export function makeOrbitTrack(layout: KeyOrbitLayout): OrbitTrack {
  const { centerX, centerY, radiusX, radiusY, visibleSlots } = layout;
  const points = Array.from({ length: TRACK_SEGMENTS }, (_, index) => {
    const angle = (2 * Math.PI * index) / TRACK_SEGMENTS;
    const depth = Math.cos(angle);
    const x = Math.round((centerX - radiusX * Math.sin(angle)) * 1000) / 1000;
    const y = Math.round((centerY + radiusY * depth * (0.93 + 0.07 * depth)) * 1000) / 1000;
    return { x, y, depth };
  });

  const samples: TrackSample[] = [];
  let length = 0;
  for (let index = 0; index <= TRACK_SEGMENTS; index += 1) {
    const point = points[(ENTRY_INDEX + index) % TRACK_SEGMENTS];
    const previous = samples[index - 1];
    if (previous) length += Math.hypot(point.x - previous.x, point.y - previous.y);
    samples.push({ ...point, distance: length });
  }
  const frontLeft = points.slice(0, QUARTER_SEGMENTS + 1);
  const front = points.slice(3 * QUARTER_SEGMENTS).concat(frontLeft);
  const rear = points.slice(QUARTER_SEGMENTS, 3 * QUARTER_SEGMENTS + 1);
  const wake = points.slice(ENTRY_INDEX).concat(frontLeft);
  return {
    samples,
    length,
    slots: visibleSlots,
    frontPath: orbitPath(front),
    rearPath: orbitPath(rear),
    wakePath: orbitPath(wake),
  };
}

function sampleTrackAtDistance(track: OrbitTrack, distance: number): Point {
  let first = 0;
  let last = track.samples.length - 1;
  while (last - first > 1) {
    const middle = (first + last) >>> 1;
    if (track.samples[middle].distance < distance) first = middle;
    else last = middle;
  }
  const a = track.samples[first];
  const b = track.samples[last];
  const span = b.distance - a.distance;
  const mix = span === 0 ? 0 : (distance - a.distance) / span;
  return {
    x: a.x + (b.x - a.x) * mix,
    y: a.y + (b.y - a.y) * mix,
    depth: a.depth + (b.depth - a.depth) * mix,
  };
}

function departureOffset(track: OrbitTrack, departureProgress = 0): number {
  const progress = Math.min(1, Math.max(0, departureProgress));
  const departure = DEPARTURE_FRACTION * progress ** 2 * (3 - 2 * progress);
  return track.length * departure;
}

export function pointOnOrbit(track: OrbitTrack, slot: number, departureProgress = 0): Point {
  const slotProgress = Math.min(1, Math.max(0, slot / Math.max(1, track.slots - 1)));
  const distance = track.length * ARC_FRACTION * slotProgress + departureOffset(track, departureProgress);
  return sampleTrackAtDistance(track, distance);
}

export function pointOnOrbitAtDistance(
  track: OrbitTrack,
  distance: number,
  departureProgress = 0,
): Point {
  const total = Math.min(
    track.length * (ARC_FRACTION + DEPARTURE_FRACTION),
    Math.max(0, distance + departureOffset(track, departureProgress)),
  );
  return sampleTrackAtDistance(track, total);
}

export function orbitArcSegmentPath(
  track: OrbitTrack,
  startDistance: number,
  endDistance: number,
  steps = 6,
): { path: string; startX: number; startY: number; endX: number; endY: number; rear: boolean } | null {
  const maxDist = track.length * (ARC_FRACTION + DEPARTURE_FRACTION);
  const start = Math.max(0, Math.min(maxDist, startDistance));
  const end = Math.max(0, Math.min(maxDist, endDistance));
  if (end - start < 3) return null;
  const count = Math.max(2, steps);
  const pts: Point[] = [];
  for (let i = 0; i <= count; i += 1) {
    pts.push(sampleTrackAtDistance(track, start + ((end - start) * i) / count));
  }
  const first = pts[0];
  const last = pts[pts.length - 1];
  const mid = pts[Math.floor(pts.length / 2)];
  return {
    path: orbitPath(pts),
    startX: first.x,
    startY: first.y,
    endX: last.x,
    endY: last.y,
    rear: mid.depth < 0,
  };
}

export function glyphMotionTrail(
  track: OrbitTrack,
  glyph: OrbitGlyph,
  now: number,
  departure: number,
): OrbitTrail | null {
  const currentDist = currentGlyphDistance(glyph, now);
  const headDist = Math.min(
    track.length * (ARC_FRACTION + DEPARTURE_FRACTION),
    Math.max(0, currentDist + departureOffset(track, departure)),
  );
  const rem = Math.max(0, 1 - Math.max(0, now - glyph.movedAt) / PUSH_DURATION_MS);
  const delta = Math.max(0, glyph.distance - glyph.fromDistance);
  const pushRaw = rem > 0 && delta > 0 ? Math.min(34, delta * 0.78 * rem * rem) : 0;
  const pushLen = Math.min(pushRaw, Math.max(0, currentDist - glyph.fromDistance));
  const glideLen = departure > 0.02 && departure < 0.94 ? 13 * Math.sin(departure * Math.PI) : 0;
  const trailLen = Math.max(pushLen, glideLen);
  if (trailLen < 3) return null;

  const seg = orbitArcSegmentPath(track, headDist - trailLen, headDist);
  if (!seg) return null;

  const pushOpacity = pushLen >= 3 ? Math.min(0.88, 0.28 + 0.65 * rem) : 0;
  const glideOpacity = glideLen >= 3 ? 0.30 * (1 - departure) : 0;
  const baseOpacity = Math.max(pushOpacity, glideOpacity);
  const depthScale = seg.rear ? 0.76 : 1;
  return {
    id: glyph.id,
    ...seg,
    opacity: baseOpacity * depthScale,
    modifier:
      MODIFIER_GLYPHS.has(glyph.glyph) || glyph.kind === "modifier" || glyph.kind === "combo",
  };
}

export function currentGlyphDistance(glyph: OrbitGlyph, now: number): number {
  const elapsed = Math.max(0, now - glyph.movedAt);
  const remaining = Math.max(0, 1 - elapsed / PUSH_DURATION_MS);
  return glyph.distance + (glyph.fromDistance - glyph.distance) * remaining ** 3;
}

export function visibleGlyphs(glyphs: OrbitGlyph[], now: number): OrbitGlyph[] {
  return glyphs.filter((glyph) => now < glyph.expiresAt);
}

export function startIdleRetirement(
  glyphs: OrbitGlyph[],
  idleAt: number,
  idleFadeMs = ORBIT_IDLE_FADE_MS,
): OrbitGlyph[] {
  return glyphs.map((glyph) => ({
    ...glyph,
    fadeAt: Math.min(glyph.fadeAt, idleAt),
    expiresAt: Math.min(glyph.expiresAt, idleAt + idleFadeMs),
  }));
}

export function glyphDeparture(glyph: OrbitGlyph, now: number): number {
  return Math.min(1, Math.max(0, (now - glyph.fadeAt) / (glyph.expiresAt - glyph.fadeAt)));
}

export type PushOrbitOptions = {
  timings?: OrbitTimings;
  fontScale?: number;
  kind?: GlyphKind;
  combineRepeats?: boolean;
};

export function pushOrbitGlyph(
  previous: OrbitGlyph[],
  id: number,
  glyph: string,
  now: number,
  capacity: number,
  reducedMotion: boolean,
  bornAt = now,
  maxDistance = Number.POSITIVE_INFINITY,
  options?: PushOrbitOptions,
): OrbitGlyph[] {
  if (capacity === 0) return [];
  const timings = options?.timings ?? orbitTimings(GLYPH_LIFETIME_MS);
  const fontScale = options?.fontScale ?? 1;
  const effectiveKind = inferGlyphKind(glyph, options?.kind);
  const active = visibleGlyphs(previous, now);

  if (options?.combineRepeats && effectiveKind !== "lock" && effectiveKind !== "ime") {
    const head = active[0];
    if (
      head &&
      inferGlyphKind(head.glyph, head.kind) === effectiveKind &&
      head.glyph === glyph &&
      now < head.fadeAt &&
      now - (head.countUpdatedAt ?? head.bornAt) <= REPEAT_COMBINE_WINDOW_MS
    ) {
      const updatedHead: OrbitGlyph = {
        ...head,
        kind: effectiveKind,
        count: (head.count ?? 1) + 1,
        countUpdatedAt: now,
        fadeAt: now + timings.lifetimeMs - timings.fadeMs,
        expiresAt: now + timings.lifetimeMs,
      };
      const next: OrbitGlyph[] = [updatedHead];
      let prevItem: OrbitGlyph = updatedHead;
      let nextDistance = 0;
      for (const item of active.slice(1)) {
        if (next.length >= capacity) break;
        nextDistance += glyphPairStep(prevItem, item, fontScale);
        if (nextDistance > maxDistance) break;
        next.push({
          ...item,
          fromDistance: reducedMotion ? nextDistance : currentGlyphDistance(item, now),
          distance: nextDistance,
          movedAt: now,
        });
        prevItem = item;
      }
      return next;
    }
  }

  const headItem: OrbitGlyph = {
    id,
    glyph,
    kind: effectiveKind,
    count: 1,
    countUpdatedAt: bornAt,
    bornAt,
    fadeAt: bornAt + timings.lifetimeMs - timings.fadeMs,
    expiresAt: bornAt + timings.lifetimeMs,
    fromDistance: 0,
    distance: 0,
    movedAt: now,
  };
  const next: OrbitGlyph[] = [headItem];
  let prevItem: OrbitGlyph = headItem;
  let nextDistance = 0;
  for (const item of active) {
    if (next.length >= capacity) break;
    nextDistance += glyphPairStep(prevItem, item, fontScale);
    if (nextDistance > maxDistance) break;
    next.push({
      ...item,
      fromDistance: reducedMotion ? nextDistance : currentGlyphDistance(item, now),
      distance: nextDistance,
      movedAt: now,
    });
    prevItem = item;
  }
  return next;
}

export function trimGlyphsToTrack(
  glyphs: OrbitGlyph[],
  capacity: number,
  maxDistance: number,
): OrbitGlyph[] {
  return glyphs
    .slice(0, capacity)
    .filter((item) => item.distance <= maxDistance);
}

export function computeMistOpacity(
  now: number,
  mistStartedAt: number,
  mistEndsAt: number,
  fadeMs = MIST_FADE_MS,
): number {
  if (mistEndsAt <= 0 || fadeMs <= 0) return 0;
  const fadeIn = Math.min(1, Math.max(0, (now - mistStartedAt) / fadeMs));
  const fadeOut = Math.min(1, Math.max(0, (mistEndsAt + fadeMs - now) / fadeMs));
  return fadeIn * fadeOut;
}

export function resumeMistStart(
  now: number,
  mistStartedAt: number,
  mistEndsAt: number,
  fadeMs = MIST_FADE_MS,
): number {
  const current = computeMistOpacity(now, mistStartedAt, mistEndsAt, fadeMs);
  if (current <= 0) return now;
  if (current >= 1) return mistStartedAt;
  return now - current * fadeMs;
}
