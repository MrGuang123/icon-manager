export type KeyOrbitLayout = {
  centerX: number;
  centerY: number;
  radiusX: number;
  radiusY: number;
  visibleSlots: number;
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
  bornAt: number;
  fadeAt: number;
  expiresAt: number;
  fromSlot: number;
  slot: number;
  movedAt: number;
};

export const MAX_ORBIT_GLYPHS = 16;
export const GLYPH_LIFETIME_MS = 2000;
export const GLYPH_FADE_MS = 480;
export const ORBIT_IDLE_MS = 1000;
export const ORBIT_IDLE_FADE_MS = 680;
const PUSH_DURATION_MS = 130;
const ARC_FRACTION = 0.75;
const DEPARTURE_FRACTION = 0.11;
const TRACK_SEGMENTS = 160;
const QUARTER_SEGMENTS = TRACK_SEGMENTS / 4;
const ENTRY_INDEX = TRACK_SEGMENTS - 6;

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

export function pointOnOrbit(track: OrbitTrack, slot: number, departureProgress = 0): Point {
  const slotProgress = Math.min(1, Math.max(0, slot / Math.max(1, track.slots - 1)));
  const progress = Math.min(1, Math.max(0, departureProgress));
  const departure = DEPARTURE_FRACTION * progress ** 2 * (3 - 2 * progress);
  const distance = track.length * (ARC_FRACTION * slotProgress + departure);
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

export function currentGlyphSlot(glyph: OrbitGlyph, now: number): number {
  const elapsed = Math.max(0, now - glyph.movedAt);
  const remaining = Math.max(0, 1 - elapsed / PUSH_DURATION_MS);
  return glyph.slot + (glyph.fromSlot - glyph.slot) * remaining ** 3;
}

export function visibleGlyphs(glyphs: OrbitGlyph[], now: number): OrbitGlyph[] {
  return glyphs.filter((glyph) => now < glyph.expiresAt);
}

export function startIdleRetirement(glyphs: OrbitGlyph[], idleAt: number): OrbitGlyph[] {
  return glyphs.map((glyph) => ({
    ...glyph,
    fadeAt: Math.min(glyph.fadeAt, idleAt),
    expiresAt: Math.min(glyph.expiresAt, idleAt + ORBIT_IDLE_FADE_MS),
  }));
}

export function glyphDeparture(glyph: OrbitGlyph, now: number): number {
  return Math.min(1, Math.max(0, (now - glyph.fadeAt) / (glyph.expiresAt - glyph.fadeAt)));
}

export function pushOrbitGlyph(
  previous: OrbitGlyph[],
  id: number,
  glyph: string,
  now: number,
  capacity: number,
  reducedMotion: boolean,
  bornAt = now,
): OrbitGlyph[] {
  if (capacity === 0) return [];
  const remaining = visibleGlyphs(previous, now).slice(0, capacity - 1);
  return [
    {
      id,
      glyph,
      bornAt,
      fadeAt: bornAt + GLYPH_LIFETIME_MS - GLYPH_FADE_MS,
      expiresAt: bornAt + GLYPH_LIFETIME_MS,
      fromSlot: 0,
      slot: 0,
      movedAt: now,
    },
    ...remaining.map((item) => ({
      ...item,
      fromSlot: reducedMotion ? item.slot + 1 : currentGlyphSlot(item, now),
      slot: item.slot + 1,
      movedAt: now,
    })),
  ];
}
