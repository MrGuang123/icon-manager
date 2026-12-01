import { useId, type CSSProperties, type RefObject } from "react";
import type { DockRingStyle } from "../types/models";

type RingStarfieldProps = {
  ringStyle: DockRingStyle;
  diskRadius: number;
  centerSize: number;
  ringRadii: readonly number[];
  focusTarget: { x: number; y: number } | null;
  parallaxRef: RefObject<HTMLDivElement | null>;
  opening: boolean;
};

type StarPoint = {
  x: number;
  y: number;
  r: number;
  opacity: number;
  delay: number;
  duration: number;
  tint: string;
  cross?: boolean;
};

function seededUnit(seed: number): number {
  const x = Math.sin(seed * 12.9898 + 78.233) * 43758.5453;
  return x - Math.floor(x);
}

function generateStars(count: number, seedOffset: number, minFrac: number, maxFrac: number): StarPoint[] {
  const tints = ["#f6efe2", "#d9e8ff", "#f4d88c", "#c8dcff", "#fff6df"];
  const stars: StarPoint[] = [];
  for (let i = 0; i < count; i += 1) {
    const angle = i * 2.399963229728653 + seededUnit(i + seedOffset) * 0.45;
    const radialUnit = Math.sqrt((i + 0.5) / count);
    const frac = minFrac + radialUnit * (maxFrac - minFrac);
    stars.push({
      x: Math.cos(angle) * frac,
      y: Math.sin(angle) * frac,
      r: 0.55 + seededUnit(i * 3 + seedOffset + 7) * 0.95,
      opacity: 0.28 + seededUnit(i * 5 + seedOffset + 13) * 0.58,
      delay: -(seededUnit(i * 7 + seedOffset + 19) * 5.2),
      duration: 3.1 + seededUnit(i * 11 + seedOffset + 29) * 2.6,
      tint: tints[i % tints.length],
      cross: i % 4 === 0,
    });
  }
  return stars;
}

const FAR_STARS = generateStars(26, 11, 0.22, 0.95);
const MID_STARS = generateStars(16, 73, 0.26, 0.93);
const NEAR_STARS = generateStars(8, 149, 0.34, 0.9);

export function RingStarfield({
  ringStyle,
  diskRadius,
  centerSize,
  ringRadii,
  focusTarget,
  parallaxRef,
  opening,
}: RingStarfieldProps) {
  const uid = useId().replace(/:/g, "");

  if (ringStyle === "classic") {
    return (
      <>
        {ringRadii.map((radius) => (
          <span
            key={radius}
            className="dock-ring-track"
            style={{ width: radius * 2, height: radius * 2 }}
          />
        ))}
      </>
    );
  }

  const diameter = Math.max(1, diskRadius * 2);
  const center = diskRadius;
  const astrolabe = ringStyle === "astrolabe";
  const tickRadius = Math.max(centerSize / 2 + 16, diskRadius - 6);
  const innerHarmonicRadius = ringRadii.length > 0
    ? Math.max(centerSize / 2 + 10, Math.min(...ringRadii) - 34)
    : centerSize / 2 + 18;
  const outerTrackRadius = ringRadii.length > 0 ? Math.max(...ringRadii) : tickRadius - 12;

  const focusRay = focusTarget
    ? (() => {
      const dist = Math.hypot(focusTarget.x, focusTarget.y);
      const startR = centerSize / 2 + 3;
      if (dist <= startR + 2) return null;
      return {
        x1: center + (focusTarget.x / dist) * startR,
        y1: center + (focusTarget.y / dist) * startR,
        x2: center + focusTarget.x,
        y2: center + focusTarget.y,
      };
    })()
    : null;

  return (
    <div className="ring-cosmic-root">
      <div className="ring-nebula-glow" />

      <div ref={parallaxRef} className="ring-parallax-stage">
        <svg
          className="ring-parallax-layer"
          style={{ "--parallax-depth": "0.42" } as CSSProperties}
          viewBox={`0 0 ${diameter} ${diameter}`}
        >
          {FAR_STARS.map((star, index) => (
            <circle
              key={`far-${index}`}
              cx={center + star.x * diskRadius}
              cy={center + star.y * diskRadius}
              r={star.r * 0.85}
              fill={star.tint}
              opacity={star.opacity * 0.65}
            />
          ))}
        </svg>

        <svg
          className="ring-parallax-layer"
          style={{ "--parallax-depth": "0.72" } as CSSProperties}
          viewBox={`0 0 ${diameter} ${diameter}`}
        >
          {MID_STARS.map((star, index) => (
            <circle
              key={`mid-${index}`}
              className="ring-star-twinkle"
              cx={center + star.x * diskRadius}
              cy={center + star.y * diskRadius}
              r={star.r}
              fill={star.tint}
              style={{
                "--star-base-opacity": star.opacity,
                animationDelay: `${star.delay.toFixed(2)}s`,
                animationDuration: `${star.duration.toFixed(2)}s`,
              } as CSSProperties}
            />
          ))}
        </svg>

        <svg
          className="ring-parallax-layer"
          style={{ "--parallax-depth": "1" } as CSSProperties}
          viewBox={`0 0 ${diameter} ${diameter}`}
        >
          {NEAR_STARS.map((star, index) => {
            const cx = center + star.x * diskRadius;
            const cy = center + star.y * diskRadius;
            const arm = star.r * 2.6;
            return (
              <g
                key={`near-${index}`}
                className="ring-star-twinkle"
                style={{
                  "--star-base-opacity": Math.min(0.95, star.opacity + 0.15),
                  animationDelay: `${star.delay.toFixed(2)}s`,
                  animationDuration: `${(star.duration + 0.6).toFixed(2)}s`,
                } as CSSProperties}
              >
                {star.cross && (
                  <path
                    d={`M ${cx - arm} ${cy} L ${cx + arm} ${cy} M ${cx} ${cy - arm} L ${cx} ${cy + arm}`}
                    stroke={star.tint}
                    strokeWidth="0.6"
                    strokeLinecap="round"
                    opacity="0.55"
                  />
                )}
                <circle cx={cx} cy={cy} r={star.r * 1.15} fill={star.tint} />
              </g>
            );
          })}
        </svg>
      </div>

      <span className="ring-meteor ring-meteor-a" />
      <span className="ring-meteor ring-meteor-b" />

      {ringRadii.map((radius) => (
        <span
          key={radius}
          className="dock-ring-track"
          style={{ width: radius * 2, height: radius * 2 }}
        />
      ))}

      {astrolabe && (
        <>
          <span
            className="ring-center-corona"
            style={{ width: centerSize + 36, height: centerSize + 36 }}
          />
          <svg className="ring-astrolabe-svg" viewBox={`0 0 ${diameter} ${diameter}`}>
            <defs>
              <linearGradient id={`${uid}-arc`} x1="0%" y1="0%" x2="100%" y2="100%">
                <stop offset="0%" stopColor="#f4d88c" stopOpacity="0" />
                <stop offset="55%" stopColor="#f4d88c" stopOpacity="0.46" />
                <stop offset="100%" stopColor="#fff4cf" stopOpacity="0.72" />
              </linearGradient>
              <radialGradient id={`${uid}-patrol`} cx="50%" cy="50%" r="50%">
                <stop offset="0%" stopColor="#fff7dd" stopOpacity="1" />
                <stop offset="45%" stopColor="#f4d88c" stopOpacity="0.78" />
                <stop offset="100%" stopColor="#f4d88c" stopOpacity="0" />
              </radialGradient>
            </defs>

            <circle
              cx={center}
              cy={center}
              r={tickRadius}
              fill="none"
              stroke="rgba(217, 182, 106, 0.22)"
              strokeWidth="0.8"
            />
            {innerHarmonicRadius > centerSize / 2 + 8 && (
              <circle
                cx={center}
                cy={center}
                r={innerHarmonicRadius}
                fill="none"
                stroke="rgba(217, 182, 106, 0.16)"
                strokeDasharray="2 5"
                strokeWidth="0.9"
              />
            )}

            {Array.from({ length: 24 }, (_, step) => {
              const angle = (step * Math.PI * 2) / 24;
              const major = step % 6 === 0;
              const innerR = tickRadius - (major ? 6.5 : 3.5);
              return (
                <line
                  key={`tick-${step}`}
                  x1={center + Math.cos(angle) * innerR}
                  y1={center + Math.sin(angle) * innerR}
                  x2={center + Math.cos(angle) * tickRadius}
                  y2={center + Math.sin(angle) * tickRadius}
                  stroke={major ? "rgba(244, 216, 140, 0.5)" : "rgba(217, 182, 106, 0.24)"}
                  strokeWidth={major ? "1.1" : "0.75"}
                />
              );
            })}

            <g
              className="ring-astrolabe-orbit"
              style={{ transformOrigin: `${center}px ${center}px` }}
            >
              <circle
                cx={center}
                cy={center}
                r={outerTrackRadius}
                fill="none"
                stroke={`url(#${uid}-arc)`}
                strokeWidth="1.25"
                strokeDasharray={`${(outerTrackRadius * 0.62).toFixed(1)} ${(outerTrackRadius * 5.7).toFixed(1)}`}
                strokeLinecap="round"
              />
              <circle
                cx={center + outerTrackRadius}
                cy={center}
                r="5.5"
                fill={`url(#${uid}-patrol)`}
              />
              <circle cx={center + outerTrackRadius} cy={center} r="1.7" fill="#fff7dd" />
            </g>

            <g
              className="ring-astrolabe-orbit-reverse"
              style={{ transformOrigin: `${center}px ${center}px` }}
            >
              <circle
                cx={center}
                cy={center}
                r={innerHarmonicRadius}
                fill="none"
                stroke="rgba(244, 216, 140, 0.24)"
                strokeWidth="0.9"
                strokeDasharray={`${(innerHarmonicRadius * 0.5).toFixed(1)} ${(innerHarmonicRadius * 5.8).toFixed(1)}`}
                strokeLinecap="round"
              />
              <circle
                cx={center - innerHarmonicRadius}
                cy={center}
                r="4"
                fill={`url(#${uid}-patrol)`}
                opacity="0.82"
              />
              <circle cx={center - innerHarmonicRadius} cy={center} r="1.25" fill="#fff7dd" />
            </g>
          </svg>
        </>
      )}

      {focusRay && (
        <svg className="ring-focus-svg" viewBox={`0 0 ${diameter} ${diameter}`}>
          <defs>
            <linearGradient
              id={`${uid}-focus`}
              gradientUnits="userSpaceOnUse"
              x1={focusRay.x1}
              y1={focusRay.y1}
              x2={focusRay.x2}
              y2={focusRay.y2}
            >
              <stop offset="0%" stopColor="#f4d88c" stopOpacity="0.14" />
              <stop offset="62%" stopColor="#f4d88c" stopOpacity="0.46" />
              <stop offset="100%" stopColor="#fff3ce" stopOpacity="0.65" />
            </linearGradient>
            <radialGradient id={`${uid}-halo`} cx="50%" cy="50%" r="50%">
              <stop offset="0%" stopColor="#f4d88c" stopOpacity="0.34" />
              <stop offset="100%" stopColor="#f4d88c" stopOpacity="0" />
            </radialGradient>
          </defs>
          <line
            x1={focusRay.x1}
            y1={focusRay.y1}
            x2={focusRay.x2}
            y2={focusRay.y2}
            stroke={`url(#${uid}-focus)`}
            strokeWidth="1.2"
            strokeLinecap="round"
          />
          <circle cx={focusRay.x2} cy={focusRay.y2} r="36" fill={`url(#${uid}-halo)`} />
        </svg>
      )}

      {opening && <span className="ring-bloom-wave" />}
    </div>
  );
}
