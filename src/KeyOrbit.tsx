import { invoke } from "@tauri-apps/api/core";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { useEffect, useState, type CSSProperties } from "react";
import { DEFAULT_DOCK_METRICS } from "./dock-layout";
import {
  currentGlyphSlot,
  glyphDeparture,
  GLYPH_LIFETIME_MS,
  makeOrbitTrack,
  MAX_ORBIT_GLYPHS,
  ORBIT_IDLE_FADE_MS,
  ORBIT_IDLE_MS,
  pointOnOrbit,
  pushOrbitGlyph,
  startIdleRetirement,
  visibleGlyphs,
  type KeyOrbitLayout,
  type OrbitGlyph,
  type OrbitTrack,
} from "./key-orbit-layout";
import "./key-orbit.css";

const ENTER_MS = 115;
const MIST_FADE_MS = 180;
const ORBIT_WAKE_MS = 260;
const BALL_RADIUS = DEFAULT_DOCK_METRICS.centerSize / 2;
const MODIFIER_GLYPHS = new Set(["⌘", "⇧", "⌥", "⌃"]);

type OrbitLight = { id: number; modifier: boolean };

type OrbitFrame = {
  layout: KeyOrbitLayout;
  track: OrbitTrack;
  mistOpacity: number;
  lights: OrbitLight[];
  glyphs: Array<{
    id: number;
    glyph: string;
    x: number;
    y: number;
    depth: number;
    opacity: number;
    scale: number;
    shine: number;
    blur: number;
    modifier: boolean;
  }>;
};

type GlyphEvent = { glyph: string; ageMs: number };

function OrbitMist({ layout, track, opacity }: { layout: KeyOrbitLayout; track: OrbitTrack; opacity: number }) {
  const { centerX, centerY } = layout;
  const layers = [
    { name: "rear", path: track.rearPath, tint: "#a5afc2", highlight: "#d6dbea" },
    { name: "front", path: track.frontPath, tint: "#c5a47c", highlight: "#efe0c2" },
  ];

  return (
    <div className="key-orbit-mist-layers" style={{
      opacity,
      "--orbit-center-x": `${centerX}px`,
      "--orbit-center-y": `${centerY}px`,
      "--orbit-ball-radius": `${BALL_RADIUS}px`,
    } as CSSProperties}>
      {layers.map(({ name, path, tint, highlight }) => {
        const gradient = `key-orbit-${name}-light`;
        const haze = `key-orbit-${name}-haze`;
        const stroke = `url(#${gradient})`;
        return (
          <div key={name} className={`key-orbit-mist-layer is-${name}`}>
            <svg className="key-orbit-mist" focusable="false">
              <defs>
                <linearGradient id={gradient} x1="0%" y1="0%" x2="100%" y2="45%">
                  <stop offset="0%" stopColor={tint} stopOpacity="0.12" />
                  <stop offset="24%" stopColor={tint} stopOpacity="0.53" />
                  <stop offset="53%" stopColor={highlight} stopOpacity="0.28" />
                  <stop offset="78%" stopColor={tint} stopOpacity="0.38" />
                  <stop offset="100%" stopColor={tint} stopOpacity="0.12" />
                </linearGradient>
                <filter id={haze} x="-15%" y="-30%" width="130%" height="160%">
                  <feGaussianBlur stdDeviation="2.4" />
                </filter>
              </defs>
              <path d={path} stroke={stroke} filter={`url(#${haze})`} className="key-orbit-mist-haze" />
              <path d={path} stroke={stroke} className="key-orbit-mist-line" />
            </svg>
          </div>
        );
      })}
    </div>
  );
}

function OrbitLights({ path, lights }: { path: string; lights: OrbitLight[] }) {
  if (lights.length === 0) return null;
  return (
    <svg className="key-orbit-lights" focusable="false" style={{
      "--orbit-wake-duration": `${ORBIT_WAKE_MS}ms`,
    } as CSSProperties}>
      {lights.map(({ id, modifier }) => (
        <g key={id} className={modifier ? "key-orbit-wake is-modifier" : "key-orbit-wake"}>
          <path className="key-orbit-wake-glow" d={path} pathLength="100" />
          <path d={path} pathLength="100" />
        </g>
      ))}
    </svg>
  );
}

type Rgb = readonly [number, number, number];
type GlyphPalette = Record<"highlight" | "ink" | "base" | "halo", readonly [Rgb, Rgb]>;

const TEXT_PALETTE: GlyphPalette = {
  highlight: [[235, 240, 248], [255, 249, 231]],
  ink: [[171, 183, 203], [236, 216, 178]],
  base: [[113, 129, 153], [189, 151, 102]],
  halo: [[148, 167, 199], [227, 184, 124]],
};

const MODIFIER_PALETTE: GlyphPalette = {
  highlight: [[232, 238, 255], [247, 243, 255]],
  ink: [[165, 183, 221], [220, 212, 248]],
  base: [[113, 130, 172], [156, 145, 207]],
  halo: [[135, 160, 214], [179, 159, 235]],
};

function glyphTint(rear: Rgb, front: Rgb, depth: number, alpha = 1) {
  const channels = rear.map((channel, index) => Math.round(channel + (front[index] - channel) * depth));
  return `rgba(${channels.join(", ")}, ${alpha})`;
}

function glyphStyle(glyph: OrbitFrame["glyphs"][number]): CSSProperties {
  const { x, y, depth, opacity, scale, shine, blur, modifier } = glyph;
  const palette = modifier ? MODIFIER_PALETTE : TEXT_PALETTE;
  return {
    transform: `translate(${x}px, ${y}px) translate(-50%, -50%) scale(${scale})`,
    zIndex: 2 + Math.round(depth * 16),
    opacity,
    "--orbit-glyph-highlight": glyphTint(...palette.highlight, depth),
    "--orbit-glyph-ink": glyphTint(...palette.ink, depth),
    "--orbit-glyph-base": glyphTint(...palette.base, depth),
    "--orbit-glyph-halo": glyphTint(...palette.halo, depth, 0.10 + 0.22 * depth + 0.15 * shine),
    "--orbit-glyph-blur": `${blur}px`,
  } as CSSProperties;
}

export function KeyOrbit() {
  const [frame, setFrame] = useState<OrbitFrame | null>(null);

  useEffect(() => {
    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
    const subscriptions: UnlistenFn[] = [];
    let disposed = false;
    let layout: KeyOrbitLayout | null = null;
    let track: ReturnType<typeof makeOrbitTrack> | null = null;
    let glyphs: OrbitGlyph[] = [];
    let id = 0;
    let mistStartedAt = 0;
    let mistEndsAt = 0;
    let lastInputAt: number | null = null;
    let animationFrame: number | null = null;

    function startIdleGlide(now: number) {
      if (lastInputAt === null || now < lastInputAt + ORBIT_IDLE_MS) return;
      const idleAt = lastInputAt + ORBIT_IDLE_MS;
      glyphs = startIdleRetirement(glyphs, idleAt);
      mistEndsAt = Math.min(mistEndsAt, idleAt + ORBIT_IDLE_FADE_MS);
      lastInputAt = null;
    }

    function paint(now: number) {
      animationFrame = null;
      if (!layout || !track || disposed) return;

      startIdleGlide(now);
      glyphs = visibleGlyphs(glyphs, now);
      if (glyphs.length === 0 && now >= mistEndsAt + MIST_FADE_MS) {
        setFrame(null);
        return;
      }

      const mistOpacity = Math.min(1, (now - mistStartedAt) / MIST_FADE_MS)
        * Math.min(1, (mistEndsAt + MIST_FADE_MS - now) / MIST_FADE_MS);
      const currentTrack = track;
      setFrame({
        layout,
        track: currentTrack,
        mistOpacity,
        lights: glyphs.slice(0, 2).filter((item) => now - item.bornAt < ORBIT_WAKE_MS)
          .map((item) => ({ id: item.id, modifier: MODIFIER_GLYPHS.has(item.glyph) })),
        glyphs: glyphs.map((item) => {
          const departure = glyphDeparture(item, now);
          const point = pointOnOrbit(
            currentTrack,
            reducedMotion.matches ? item.slot : currentGlyphSlot(item, now),
            reducedMotion.matches ? 0 : departure,
          );
          const age = Math.max(0, now - item.bornAt);
          const depth = (point.depth + 1) / 2;
          const enter = reducedMotion.matches ? 1 : Math.min(1, age / ENTER_MS);
          const fade = 1 - departure * departure * (3 - 2 * departure);
          const entryScale = 1 - 0.13 * (1 - enter) ** 3 + 0.035 * Math.sin(enter * Math.PI);
          return {
            id: item.id,
            glyph: item.glyph,
            ...point,
            depth,
            scale: (0.76 + 0.39 * depth) * entryScale,
            opacity: (0.65 + 0.31 * depth) * enter * fade,
            shine: 1 - Math.min(1, age / ORBIT_WAKE_MS),
            blur: reducedMotion.matches ? 0 : 0.95 * departure ** 2,
            modifier: MODIFIER_GLYPHS.has(item.glyph),
          };
        }),
      });
      requestPaint();
    }

    function requestPaint() {
      if (animationFrame === null) animationFrame = window.requestAnimationFrame(paint);
    }

    function clear() {
      glyphs = [];
      mistEndsAt = 0;
      lastInputAt = null;
      if (animationFrame !== null) window.cancelAnimationFrame(animationFrame);
      animationFrame = null;
      if (!disposed) setFrame(null);
    }

    function dispose() {
      if (disposed) return;
      disposed = true;
      clear();
      subscriptions.forEach(unsubscribeSafely);
    }

    async function listenInWindow() {
      const view = getCurrentWebviewWindow();
      await Promise.all([
        view.listen<KeyOrbitLayout>("key-orbit-layout", ({ payload }) => {
          if (disposed) return;
          const visibleSlots = Math.min(MAX_ORBIT_GLYPHS, Math.max(0, payload.visibleSlots));
          layout = { ...payload, visibleSlots };
          track = makeOrbitTrack(layout);
          glyphs = glyphs.slice(0, visibleSlots);
          if (visibleSlots === 0) clear();
          else if (mistEndsAt > 0) requestPaint();
        }).then(retainSubscription),
        view.listen<GlyphEvent>("key-orbit-glyph", ({ payload }) => {
          if (disposed || !layout?.visibleSlots) return;
          const now = performance.now();
          const bornAt = now - payload.ageMs;
          startIdleGlide(bornAt);
          if (mistEndsAt === 0 || now >= mistEndsAt + MIST_FADE_MS) mistStartedAt = now;
          lastInputAt = bornAt;
          mistEndsAt = Math.max(mistEndsAt, bornAt + GLYPH_LIFETIME_MS);
          glyphs = pushOrbitGlyph(glyphs, ++id, payload.glyph, now, layout.visibleSlots, reducedMotion.matches, bornAt);
          requestPaint();
        }).then(retainSubscription),
        view.listen("key-orbit-clear", () => {
          if (!disposed) clear();
        }).then(retainSubscription),
      ]);
      if (!disposed) await invoke("key_orbit_ready");
    }

    function retainSubscription(unsubscribe: UnlistenFn) {
      if (disposed) unsubscribeSafely(unsubscribe);
      else subscriptions.push(unsubscribe);
    }

    function unsubscribeSafely(unsubscribe: UnlistenFn) {
      void Promise.resolve(unsubscribe()).catch(() => {});
    }

    void listenInWindow().catch((error) => {
      if (disposed) return;
      console.error("无法初始化按键展示浮层。", error);
      clear();
      dispose();
    });
    return dispose;
  }, []);

  if (!frame) return null;
  const { layout, track, mistOpacity, lights, glyphs } = frame;
  return (
    <div className="key-orbit" aria-hidden="true">
      <OrbitMist layout={layout} track={track} opacity={mistOpacity} />
      <OrbitLights path={track.wakePath} lights={lights} />
      {glyphs.map((glyph) => (
        <span key={glyph.id} className={glyph.modifier ? "key-orbit-glyph is-modifier" : "key-orbit-glyph"}
          style={glyphStyle(glyph)}>
          <span className="key-orbit-glyph-ink">{glyph.glyph}</span>
        </span>
      ))}
    </div>
  );
}
