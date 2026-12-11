import {
  pointOnOrbitAtDistance,
  type KeyOrbitLayout,
  type OrbitTrack,
} from "./key-orbit-layout.ts";
import type { KeyOrbitThemePreset } from "./key-orbit-themes.ts";

export const AMBIENT_STAR_COUNT = 10;
export const MAX_SPARK_STARS = 18;
export const SPARKS_PER_KEY = 2;
export const SPARK_MIN_LIFE_MS = 680;
export const SPARK_MAX_LIFE_MS = 1040;
export const SPARK_GRAVITY = 15;

export type SparkStar = {
  id: number;
  bornAt: number;
  lifeMs: number;
  x: number;
  y: number;
  vx: number;
  vy: number;
  radius: number;
  twinklePhase: number;
  modifier: boolean;
  cross: boolean;
};

export type RenderedStar = {
  x: number;
  y: number;
  radius: number;
  opacity: number;
  rear: boolean;
  modifier: boolean;
  cross: boolean;
};

type AmbientStarSeed = {
  distanceFrac: number;
  radialOffset: number;
  driftSpeed: number;
  bobAmp: number;
  bobFreq: number;
  twinklePhase: number;
  twinkleFreq: number;
  radius: number;
  modifier: boolean;
  cross: boolean;
};

function seededUnit(seed: number): number {
  const x = Math.sin(seed * 12.9898 + 78.233) * 43758.5453;
  return x - Math.floor(x);
}

const AMBIENT_STARS: readonly AmbientStarSeed[] = Array.from(
  { length: AMBIENT_STAR_COUNT },
  (_, index) => {
    const u1 = seededUnit(index * 7 + 3);
    const u2 = seededUnit(index * 11 + 17);
    const u3 = seededUnit(index * 13 + 29);
    const u4 = seededUnit(index * 17 + 41);
    const sign = index % 2 === 0 ? 1 : -1;
    return {
      distanceFrac: (index + 0.35 + u1 * 0.3) / AMBIENT_STAR_COUNT,
      radialOffset: sign * (7 + u2 * 6),
      driftSpeed: 0.0055 + u3 * 0.0045,
      bobAmp: 1.6 + u4 * 1.8,
      bobFreq: 0.0018 + u1 * 0.0014,
      twinklePhase: u2 * Math.PI * 2,
      twinkleFreq: 0.0032 + u3 * 0.0022,
      radius: 0.95 + u4 * 0.9,
      modifier: index % 3 === 1,
      cross: index % 3 === 0,
    };
  },
);

export function pruneExpiredSparks(sparks: readonly SparkStar[], now: number): SparkStar[] {
  return sparks.filter((spark) => now >= spark.bornAt && now - spark.bornAt < spark.lifeMs);
}

export function spawnKeySparks(
  sparks: readonly SparkStar[],
  track: OrbitTrack,
  now: number,
  modifier: boolean,
  fontScale: number,
  seed: number,
): SparkStar[] {
  const live = pruneExpiredSparks(sparks, now);
  if (track.length <= 0) {
    return live;
  }

  const p0 = pointOnOrbitAtDistance(track, 0);
  const p1 = pointOnOrbitAtDistance(track, Math.min(6, track.length * 0.05));
  const tLen = Math.hypot(p1.x - p0.x, p1.y - p0.y) || 1;
  const tx = (p1.x - p0.x) / tLen;
  const ty = (p1.y - p0.y) / tLen;
  // Normal perpendicular to entry tangent, pointing gently outward/downward.
  const nx = -ty;
  const ny = tx;

  const scale = Math.max(0.75, fontScale);
  const spawned: SparkStar[] = [];
  for (let i = 0; i < SPARKS_PER_KEY; i += 1) {
    const s = seed * 19 + i * 31 + 5;
    const uPos = seededUnit(s);
    const uVel = seededUnit(s + 7);
    const uLife = seededUnit(s + 13);
    const uSize = seededUnit(s + 23);
    const side = i % 2 === 0 ? 1 : -1;

    const tangentJitter = (uPos - 0.5) * 8 * scale;
    const normalJitter = side * (3 + uVel * 6) * scale;
    const tangentSpeed = (0.012 + uVel * 0.014) * scale;
    const normalSpeed = side * (0.008 + uPos * 0.014) * scale;

    spawned.push({
      id: seed * SPARKS_PER_KEY + i,
      bornAt: now,
      lifeMs: Math.round(SPARK_MIN_LIFE_MS + uLife * (SPARK_MAX_LIFE_MS - SPARK_MIN_LIFE_MS)),
      x: p0.x + tx * tangentJitter + nx * normalJitter,
      y: p0.y + ty * tangentJitter + ny * normalJitter,
      vx: tx * tangentSpeed + nx * normalSpeed,
      vy: ty * tangentSpeed + ny * normalSpeed - 0.008 * scale,
      radius: (1.1 + uSize * 1.0) * Math.min(1.15, scale),
      twinklePhase: uSize * Math.PI * 2,
      modifier: modifier || (i === 1 && uPos > 0.65),
      cross: i === 0 ? uSize > 0.35 : uLife > 0.72,
    });
  }

  const combined = [...live, ...spawned];
  if (combined.length <= MAX_SPARK_STARS) {
    return combined;
  }
  return combined.slice(combined.length - MAX_SPARK_STARS);
}

export function sampleOrbitStars(
  track: OrbitTrack,
  layout: Pick<KeyOrbitLayout, "centerX" | "centerY" | "fontScale">,
  sparks: readonly SparkStar[],
  now: number,
  mistOpacity: number,
): RenderedStar[] {
  const rendered: RenderedStar[] = [];
  const scale = Math.max(0.75, layout.fontScale ?? 1);

  if (mistOpacity > 0.01 && track.length > 0) {
    for (const seed of AMBIENT_STARS) {
      const distance =
        (((seed.distanceFrac * track.length + now * seed.driftSpeed) % track.length) +
          track.length) %
        track.length;
      const point = pointOnOrbitAtDistance(track, distance);
      const dx = point.x - layout.centerX;
      const dy = point.y - layout.centerY;
      const dist = Math.hypot(dx, dy) || 1;
      const radial = seed.radialOffset * scale;
      const bob = Math.sin(now * seed.bobFreq + seed.twinklePhase) * seed.bobAmp;
      const twinkle = 0.56 + 0.44 * Math.sin(now * seed.twinkleFreq + seed.twinklePhase);
      const depth01 = (point.depth + 1) / 2;
      const opacity = Math.min(1, mistOpacity * twinkle * (0.58 + 0.38 * depth01));

      if (opacity <= 0.02) continue;
      rendered.push({
        x: point.x + (dx / dist) * radial,
        y: point.y + (dy / dist) * radial + bob,
        radius: seed.radius * (0.88 + 0.24 * depth01) * Math.min(1.15, scale),
        opacity,
        rear: point.depth < 0,
        modifier: seed.modifier,
        cross: seed.cross,
      });
    }
  }

  for (const spark of sparks) {
    const age = now - spark.bornAt;
    if (age < 0 || age >= spark.lifeMs) continue;
    const progress = age / spark.lifeMs;
    const fadeIn = Math.min(1, age / 60);
    const fadeOut = 1 - progress * progress;
    const twinkle = 0.72 + 0.28 * Math.sin(age * 0.018 + spark.twinklePhase);
    const opacity = fadeIn * fadeOut * twinkle;
    if (opacity <= 0.02) continue;

    const tSec = age / 1000;
    rendered.push({
      x: spark.x + spark.vx * age,
      y: spark.y + spark.vy * age + 0.5 * SPARK_GRAVITY * tSec * tSec,
      radius: spark.radius * (1 - 0.22 * progress),
      opacity,
      rear: false,
      modifier: spark.modifier,
      cross: spark.cross,
    });
  }

  return rendered;
}

export function drawStarLayer(
  canvas: HTMLCanvasElement | null,
  stars: readonly RenderedStar[],
  rear: boolean,
  theme: KeyOrbitThemePreset,
): void {
  if (!canvas) return;
  const width = canvas.clientWidth;
  const height = canvas.clientHeight;
  if (width <= 0 || height <= 0) return;

  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const targetWidth = Math.round(width * dpr);
  const targetHeight = Math.round(height * dpr);
  if (canvas.width !== targetWidth || canvas.height !== targetHeight) {
    canvas.width = targetWidth;
    canvas.height = targetHeight;
  }

  const ctx = canvas.getContext("2d");
  if (!ctx) return;

  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, width, height);

  for (const star of stars) {
    if (star.rear !== rear || star.opacity <= 0.02) continue;
    const color = star.modifier ? theme.trailModifier.head : theme.trailText.head;
    const glint = star.modifier ? theme.modifierGlint : theme.textGlint;

    // Subtle dark backing preserves readability on bright desktop wallpapers without blur filters.
    ctx.globalAlpha = star.opacity * 0.42;
    ctx.fillStyle = "rgb(12, 9, 16)";
    ctx.beginPath();
    ctx.arc(star.x, star.y, star.radius + 0.65, 0, Math.PI * 2);
    ctx.fill();

    if (star.cross) {
      const arm = star.radius * 2.55;
      ctx.globalAlpha = star.opacity * 0.88;
      ctx.strokeStyle = color;
      ctx.lineWidth = 0.85;
      ctx.lineCap = "round";
      ctx.beginPath();
      ctx.moveTo(star.x - arm, star.y);
      ctx.lineTo(star.x + arm, star.y);
      ctx.moveTo(star.x, star.y - arm);
      ctx.lineTo(star.x, star.y + arm);
      ctx.stroke();
    }

    ctx.globalAlpha = star.opacity;
    ctx.fillStyle = star.cross ? glint : color;
    ctx.beginPath();
    ctx.arc(star.x, star.y, star.radius, 0, Math.PI * 2);
    ctx.fill();
  }
  ctx.globalAlpha = 1;
}
