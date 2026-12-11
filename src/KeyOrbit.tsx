import { invoke } from "@tauri-apps/api/core";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { memo, useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import { DEFAULT_DOCK_METRICS } from "./dock-layout";
import {
  computeMistOpacity,
  currentGlyphDistance,
  FUNCTION_KEY_GLYPHS,
  glyphDeparture,
  glyphMotionTrail,
  GLYPH_LIFETIME_MS,
  inferGlyphKind,
  makeOrbitTrack,
  maxOrbitArcDistance,
  MAX_ORBIT_GLYPHS,
  MIST_FADE_MS,
  MODIFIER_GLYPHS,
  orbitTimings,
  pointOnOrbitAtDistance,
  pushOrbitGlyph,
  resumeMistStart,
  splitComboGlyph,
  startIdleRetirement,
  trimGlyphsToTrack,
  visibleGlyphs,
  type GlyphKind,
  type KeyOrbitLayout,
  type OrbitGlyph,
  type OrbitTrack,
  type OrbitTrail,
} from "./key-orbit-layout";
import {
  getKeyOrbitTheme,
  type KeyOrbitThemePreset,
  type Rgb,
} from "./key-orbit-themes";
import {
  drawStarLayer,
  pruneExpiredSparks,
  sampleOrbitStars,
  spawnKeySparks,
  type RenderedStar,
  type SparkStar,
} from "./key-orbit-stars";
import "./key-orbit.css";

const ENTER_MS = 115;
const ENTRY_SWEEP_MS = 340;
const ORBIT_WAKE_MS = 260;
const IDLE_HIDE_MS = 3500;
const BALL_RADIUS = DEFAULT_DOCK_METRICS.centerSize / 2;
const FOCUS_BALL_RADIUS = 42;

type OrbitLight = { id: number; modifier: boolean };

type RenderedGlyph = {
  id: number;
  glyph: string;
  kind: GlyphKind;
  count: number;
  x: number;
  y: number;
  depth: number;
  opacity: number;
  scale: number;
  shine: number;
  blur: number;
  entering: boolean;
  special: boolean;
  fnKey: boolean;
  modifier: boolean;
};

type OrbitFrame = {
  layout: KeyOrbitLayout;
  track: OrbitTrack;
  mistOpacity: number;
  lights: OrbitLight[];
  trails: OrbitTrail[];
  glyphs: RenderedGlyph[];
};

type GlyphEvent = { glyph: string; kind?: GlyphKind; ageMs: number; seq: number };

const OrbitMistSvg = memo(function OrbitMistSvg({
  name,
  path,
  tint,
  highlight,
}: {
  name: string;
  path: string;
  tint: string;
  highlight: string;
}) {
  const gradient = `key-orbit-${name}-light`;
  const haze = `key-orbit-${name}-haze`;
  const stroke = `url(#${gradient})`;
  return (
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
  );
});

const OrbitLights = memo(function OrbitLights({
  path,
  lights,
}: {
  path: string;
  lights: OrbitLight[];
}) {
  if (lights.length === 0) return null;
  return (
    <svg
      className="key-orbit-lights"
      focusable="false"
      style={{ "--orbit-wake-duration": `${ORBIT_WAKE_MS}ms` } as CSSProperties}
    >
      {lights.map(({ id, modifier }) => (
        <g key={id} className={modifier ? "key-orbit-wake is-modifier" : "key-orbit-wake"}>
          <path className="key-orbit-wake-glow" d={path} pathLength="100" />
          <path d={path} pathLength="100" />
        </g>
      ))}
    </svg>
  );
});

function OrbitTrails({
  layer,
  trails,
  theme,
}: {
  layer: "rear" | "front";
  trails: OrbitTrail[];
  theme: KeyOrbitThemePreset;
}) {
  if (trails.length === 0) return null;
  return (
    <div className={`key-orbit-trails-layer is-${layer}`}>
      <svg className="key-orbit-trails" focusable="false">
        <defs>
          {trails.map((trail) => {
            const gradId = `key-orbit-trail-${layer}-${trail.id}`;
            const colors = trail.modifier ? theme.trailModifier : theme.trailText;
            return (
              <linearGradient
                key={gradId}
                id={gradId}
                gradientUnits="userSpaceOnUse"
                x1={trail.startX}
                y1={trail.startY}
                x2={trail.endX}
                y2={trail.endY}
              >
                <stop offset="0%" stopColor={colors.mid} stopOpacity="0" />
                <stop offset="52%" stopColor={colors.mid} stopOpacity="0.45" />
                <stop offset="100%" stopColor={colors.head} stopOpacity="0.95" />
              </linearGradient>
            );
          })}
        </defs>
        {trails.map((trail) => {
          const stroke = `url(#key-orbit-trail-${layer}-${trail.id})`;
          return (
            <g key={trail.id}>
              <path
                className="key-orbit-trail-glow"
                d={trail.path}
                stroke={stroke}
                style={{ opacity: trail.opacity * 0.42 }}
              />
              <path
                className="key-orbit-trail-core"
                d={trail.path}
                stroke={stroke}
                style={{ opacity: trail.opacity }}
              />
            </g>
          );
        })}
      </svg>
    </div>
  );
}

function glyphTint(rear: Rgb, front: Rgb, depth: number, alpha = 1) {
  const channels = rear.map((channel, index) => Math.round(channel + (front[index] - channel) * depth));
  return `rgba(${channels.join(", ")}, ${alpha})`;
}

function glyphStyle(glyph: RenderedGlyph, theme: KeyOrbitThemePreset): CSSProperties {
  const { x, y, depth, opacity, scale, shine, blur, modifier } = glyph;
  const palette = modifier ? theme.modifier : theme.text;
  const style: Record<string, string | number> = {
    transform: `translate(${x}px, ${y}px) translate(-50%, -50%) scale(${scale})`,
    zIndex: 2 + Math.round(depth * 16),
    opacity,
    "--orbit-glyph-highlight": glyphTint(...palette.highlight, depth),
    "--orbit-glyph-ink": glyphTint(...palette.ink, depth),
    "--orbit-glyph-base": glyphTint(...palette.base, depth),
    "--orbit-glyph-glint": modifier ? theme.modifierGlint : theme.textGlint,
    "--orbit-glyph-halo": glyphTint(...palette.halo, depth, 0.14 + 0.24 * depth + 0.16 * shine),
    "--orbit-combo-mod-ink": glyphTint(...theme.modifier.ink, depth),
  };
  if (blur > 0.04) {
    style["--orbit-glyph-blur"] = `${blur}px`;
  }
  return style as CSSProperties;
}

function LockBadgeIcon() {
  return (
    <span className="key-orbit-lock-pill" title="安全输入已保护">
      <svg
        className="key-orbit-lock-svg"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      >
        <rect x="5" y="11" width="14" height="10" rx="2.5" />
        <path d="M8 11V7a4 4 0 0 1 8 0v4" />
      </svg>
    </span>
  );
}

function GlyphLayer({
  layer,
  glyphs,
  theme,
}: {
  layer: "rear" | "front";
  glyphs: RenderedGlyph[];
  theme: KeyOrbitThemePreset;
}) {
  if (glyphs.length === 0) return null;
  return (
    <div className={`key-orbit-glyphs is-${layer}`}>
      {glyphs.map((glyph) => {
        const className = [
          "key-orbit-glyph",
          glyph.special ? "is-special" : "",
          glyph.fnKey ? "is-fn" : "",
          glyph.modifier ? "is-modifier" : "",
          glyph.kind === "combo" ? "is-combo" : "",
          glyph.kind === "lock" ? "is-lock" : "",
          glyph.kind === "ime" ? "is-ime" : "",
          glyph.entering ? "is-entering" : "",
          glyph.blur > 0.04 ? "is-departing" : "",
        ].filter(Boolean).join(" ");
        const combo = glyph.kind === "combo" ? splitComboGlyph(glyph.glyph) : null;
        return (
          <span key={glyph.id} className={className} style={glyphStyle(glyph, theme)}>
            {glyph.kind === "lock" ? (
              <LockBadgeIcon />
            ) : combo ? (
              <span className="key-orbit-combo-pill">
                <span className="key-orbit-combo-mods">{combo.modifiers.join("")}</span>
                <span className="key-orbit-combo-key">{combo.key}</span>
              </span>
            ) : glyph.kind === "ime" ? (
              <span className="key-orbit-ime-pill">{glyph.glyph}</span>
            ) : (
              <span className="key-orbit-glyph-ink">{glyph.glyph}</span>
            )}
            {glyph.count > 1 && (
              <span key={glyph.count} className="key-orbit-repeat-badge">
                ×{glyph.count}
              </span>
            )}
          </span>
        );
      })}
    </div>
  );
}

export function KeyOrbit() {
  const [frame, setFrame] = useState<OrbitFrame | null>(null);
  const rearStarsCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const frontStarsCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const starsToDrawRef = useRef<RenderedStar[]>([]);

  useEffect(() => {
    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
    const subscriptions: UnlistenFn[] = [];
    let disposed = false;
    let layout: KeyOrbitLayout | null = null;
    let track: ReturnType<typeof makeOrbitTrack> | null = null;
    let glyphs: OrbitGlyph[] = [];
    let sparks: SparkStar[] = [];
    let id = 0;
    let mistStartedAt = 0;
    let mistEndsAt = 0;
    let lastInputAt: number | null = null;
    let lastSeq = 0;
    let animationFrame: number | null = null;
    let idleHideTimer: number | null = null;

    function cancelIdleHide() {
      if (idleHideTimer !== null) {
        window.clearTimeout(idleHideTimer);
        idleHideTimer = null;
      }
    }

    function scheduleIdleHide() {
      if (lastSeq === 0 || idleHideTimer !== null) return;
      const targetSeq = lastSeq;
      idleHideTimer = window.setTimeout(() => {
        idleHideTimer = null;
        if (disposed) return;
        void invoke("hide_key_orbit_if_idle", { lastSeq: targetSeq }).catch(() => {});
      }, IDLE_HIDE_MS);
    }

    function startIdleGlide(now: number) {
      if (lastInputAt === null) return;
      const timings = orbitTimings(layout?.lifetimeMs ?? GLYPH_LIFETIME_MS);
      if (now < lastInputAt + timings.idleMs) return;
      const idleAt = lastInputAt + timings.idleMs;
      glyphs = startIdleRetirement(glyphs, idleAt, timings.idleFadeMs);
      mistEndsAt = Math.min(mistEndsAt, idleAt + timings.idleFadeMs);
      lastInputAt = null;
    }

    function paint(now: number) {
      animationFrame = null;
      if (!layout || !track || disposed) return;

      startIdleGlide(now);
      sparks = pruneExpiredSparks(sparks, now);
      glyphs = visibleGlyphs(glyphs, now);
      if (glyphs.length === 0 && now >= mistEndsAt + MIST_FADE_MS && sparks.length === 0) {
        starsToDrawRef.current = [];
        setFrame(null);
        scheduleIdleHide();
        return;
      }

      const mistOpacity = computeMistOpacity(now, mistStartedAt, mistEndsAt, MIST_FADE_MS);
      starsToDrawRef.current = reducedMotion.matches
        ? []
        : sampleOrbitStars(track, layout, sparks, now, mistOpacity);
      const currentTrack = track;
      const trails: OrbitTrail[] = [];
      const renderedGlyphs: RenderedGlyph[] = glyphs.map((item) => {
        const departure = glyphDeparture(item, now);
        const point = pointOnOrbitAtDistance(
          currentTrack,
          reducedMotion.matches ? item.distance : currentGlyphDistance(item, now),
          reducedMotion.matches ? 0 : departure,
        );
        if (!reducedMotion.matches) {
          const trail = glyphMotionTrail(currentTrack, item, now, departure);
          if (trail) trails.push(trail);
        }
        const age = Math.max(0, now - item.bornAt);
        const depth = (point.depth + 1) / 2;
        const enter = reducedMotion.matches ? 1 : Math.min(1, age / ENTER_MS);
        const fade = 1 - departure * departure * (3 - 2 * departure);
        const entryScale = 1 - 0.13 * (1 - enter) ** 3 + 0.035 * Math.sin(enter * Math.PI);
        const effectiveKind = inferGlyphKind(item.glyph, item.kind);
        return {
          id: item.id,
          glyph: item.glyph,
          kind: effectiveKind,
          count: item.count ?? 1,
          ...point,
          depth,
          scale: (1 + 0.12 * depth) * entryScale,
          opacity: (0.72 + 0.26 * depth) * enter * fade,
          shine: 1 - Math.min(1, age / ORBIT_WAKE_MS),
          blur: reducedMotion.matches ? 0 : 0.95 * departure ** 2,
          entering: !reducedMotion.matches && age < ENTRY_SWEEP_MS,
          special: effectiveKind === "action" || effectiveKind === "modifier",
          fnKey: effectiveKind === "action" && FUNCTION_KEY_GLYPHS.has(item.glyph),
          modifier: effectiveKind === "modifier",
        };
      });

      setFrame({
        layout,
        track: currentTrack,
        mistOpacity,
        lights: glyphs.slice(0, 4).filter((item) => now - item.bornAt < ORBIT_WAKE_MS)
          .map((item) => ({
            id: item.id,
            modifier:
              MODIFIER_GLYPHS.has(item.glyph) || item.kind === "modifier" || item.kind === "combo",
          })),
        trails,
        glyphs: renderedGlyphs,
      });
      requestPaint();
    }

    function requestPaint() {
      if (animationFrame === null) animationFrame = window.requestAnimationFrame(paint);
    }

    function clear() {
      cancelIdleHide();
      glyphs = [];
      sparks = [];
      starsToDrawRef.current = [];
      mistStartedAt = 0;
      mistEndsAt = 0;
      lastInputAt = null;
      lastSeq = 0;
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
          glyphs = trimGlyphsToTrack(glyphs, visibleSlots, maxOrbitArcDistance(track));
          if (visibleSlots === 0) clear();
          else if (mistEndsAt > 0) requestPaint();
        }).then(retainSubscription),
        view.listen<GlyphEvent>("key-orbit-glyph", ({ payload }) => {
          if (disposed || !layout?.visibleSlots || !track) return;
          cancelIdleHide();
          lastSeq = Math.max(lastSeq, payload.seq);
          const now = performance.now();
          const bornAt = now - payload.ageMs;
          const timings = orbitTimings(layout.lifetimeMs ?? GLYPH_LIFETIME_MS);
          const fontScale = layout.fontScale ?? 1;
          startIdleGlide(bornAt);
          mistStartedAt = resumeMistStart(now, mistStartedAt, mistEndsAt, MIST_FADE_MS);
          lastInputAt = lastInputAt === null ? bornAt : Math.max(lastInputAt, bornAt);
          mistEndsAt = Math.max(mistEndsAt, bornAt + timings.lifetimeMs);
          glyphs = pushOrbitGlyph(
            glyphs,
            ++id,
            payload.glyph,
            now,
            layout.visibleSlots,
            reducedMotion.matches,
            bornAt,
            maxOrbitArcDistance(track),
            {
              timings,
              fontScale,
              kind: payload.kind,
              combineRepeats: layout.combineRepeats ?? false,
            },
          );
          if (!reducedMotion.matches && payload.kind !== "lock") {
            const isMod =
              payload.kind === "modifier"
              || payload.kind === "combo"
              || MODIFIER_GLYPHS.has(payload.glyph);
            sparks = spawnKeySparks(sparks, track, now, isMod, fontScale, id);
          }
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

  useLayoutEffect(() => {
    if (!frame) return;
    const theme = getKeyOrbitTheme(frame.layout.theme);
    drawStarLayer(rearStarsCanvasRef.current, starsToDrawRef.current, true, theme);
    drawStarLayer(frontStarsCanvasRef.current, starsToDrawRef.current, false, theme);
  }, [frame]);

  if (!frame) return null;
  const { layout, track, mistOpacity, lights, trails, glyphs } = frame;
  const theme = getKeyOrbitTheme(layout.theme);
  const ballRadius = layout.focusRingActive ? FOCUS_BALL_RADIUS : BALL_RADIUS;
  const rearTrails = trails.filter((trail) => trail.rear);
  const frontTrails = trails.filter((trail) => !trail.rear);
  const rearGlyphs = glyphs.filter((glyph) => glyph.depth < 0.5);
  const frontGlyphs = glyphs.filter((glyph) => glyph.depth >= 0.5);

  return (
    <div
      className="key-orbit"
      aria-hidden="true"
      style={{
        "--orbit-center-x": `${layout.centerX}px`,
        "--orbit-center-y": `${layout.centerY}px`,
        "--orbit-ball-radius": `${ballRadius}px`,
        "--orbit-font-scale": layout.fontScale ?? 1,
        "--orbit-theme-wake-line": theme.wakeText.line,
        "--orbit-theme-wake-halo": theme.wakeText.halo,
        "--orbit-theme-mod-wake-line": theme.wakeModifier.line,
        "--orbit-theme-mod-wake-halo": theme.wakeModifier.halo,
        "--orbit-mod-ring-border": theme.modifierRing.border,
        "--orbit-mod-ring-inset": theme.modifierRing.inset,
        "--orbit-mod-ring-glow": theme.modifierRing.glow,
        "--orbit-mod-sweep-head": theme.modifierRing.sweepHead,
        "--orbit-mod-sweep-tail": theme.modifierRing.sweepTail,
      } as CSSProperties}
    >
      <div className="key-orbit-mist-layer is-rear" style={{ opacity: mistOpacity * 0.78 }}>
        <OrbitMistSvg
          name="rear"
          path={track.rearPath}
          tint={theme.mistRear.tint}
          highlight={theme.mistRear.highlight}
        />
      </div>
      <canvas ref={rearStarsCanvasRef} className="key-orbit-stars-layer is-rear" />
      <OrbitTrails layer="rear" trails={rearTrails} theme={theme} />
      <GlyphLayer layer="rear" glyphs={rearGlyphs} theme={theme} />
      <div className="key-orbit-mist-layer is-front" style={{ opacity: mistOpacity }}>
        <OrbitMistSvg
          name="front"
          path={track.frontPath}
          tint={theme.mistFront.tint}
          highlight={theme.mistFront.highlight}
        />
      </div>
      <OrbitLights path={track.wakePath} lights={lights} />
      <canvas ref={frontStarsCanvasRef} className="key-orbit-stars-layer is-front" />
      <OrbitTrails layer="front" trails={frontTrails} theme={theme} />
      <GlyphLayer layer="front" glyphs={frontGlyphs} theme={theme} />
    </div>
  );
}
