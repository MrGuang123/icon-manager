import { useId } from "react";
import type { FocusTimerStatus } from "../utils/focusTimer";

function YinYangMark() {
  return (
    <svg className="yin-yang-mark" viewBox="0 0 100 100" aria-hidden="true">
      <circle cx="50" cy="50" r="50" fill="#f4f0e6" />
      <path fill="#1b1b1b" d="M50 0a50 50 0 1 0 0 100 25 25 0 1 0 0-50 25 25 0 1 1 0-50" />
      <circle cx="50" cy="25" r="8" fill="#1b1b1b" />
      <circle cx="50" cy="75" r="8" fill="#f4f0e6" />
    </svg>
  );
}

const VIEW_CENTER = 65;
const RING_RADIUS = 48.8;
const RING_CIRCUMFERENCE = 2 * Math.PI * RING_RADIUS;

export type YinYangFocusVisual = {
  status: FocusTimerStatus;
  progress: number;
  remainingSeconds: number;
};

export function YinYangBall({ focus }: { focus?: YinYangFocusVisual }) {
  const uid = useId().replace(/:/g, "");
  const showRing = focus != null && focus.status !== "idle";
  const clamped = focus ? Math.max(0, Math.min(1, focus.progress)) : 0;
  const completed = focus?.status === "completed";
  const paused = focus?.status === "paused";
  const running = focus?.status === "running";
  const urgent = running && focus.remainingSeconds > 0 && focus.remainingSeconds <= 60;

  const dashOffset = completed ? 0 : RING_CIRCUMFERENCE * (1 - clamped);
  const tipAngle = -Math.PI / 2 + clamped * Math.PI * 2;
  const tipX = VIEW_CENTER + RING_RADIUS * Math.cos(tipAngle);
  const tipY = VIEW_CENTER + RING_RADIUS * Math.sin(tipAngle);

  const haloRingGradId = `${uid}-halo-ring-grad`;
  const haloAuraGradId = `${uid}-halo-aura-grad`;

  const ringClassName = [
    "yin-yang-focus-ring",
    paused ? "is-paused" : "",
    completed ? "is-completed" : "",
    urgent ? "is-urgent" : "",
  ].filter(Boolean).join(" ");

  return (
    <span className={showRing ? "yin-yang has-focus-ring" : "yin-yang"}>
      <span className="yin-yang-spin">
        <YinYangMark />
      </span>
      <span className="yin-yang-light" />
      {showRing && (
        <svg className={ringClassName} viewBox="0 0 130 130" aria-hidden="true">
          <defs>
            <linearGradient id={haloRingGradId} x1="0%" y1="0%" x2="100%" y2="100%">
              <stop offset="0%" stopColor="#5ceeff" />
              <stop offset="35%" stopColor="#a78bfa" />
              <stop offset="70%" stopColor="#ff7ac6" />
              <stop offset="100%" stopColor="#ffd36e" />
            </linearGradient>
            <radialGradient id={haloAuraGradId} cx="50%" cy="50%" r="50%">
              <stop offset="0%" stopColor="#ffffff" stopOpacity="0.52" />
              <stop offset="38%" stopColor="#68e8ff" stopOpacity="0.34" />
              <stop offset="72%" stopColor="#b97cff" stopOpacity="0.18" />
              <stop offset="100%" stopColor="#ff7ac6" stopOpacity="0" />
            </radialGradient>
          </defs>

          {/* 等宽墨绿色底环 */}
          <circle
            className="focus-track-bg"
            cx={VIEW_CENTER}
            cy={VIEW_CENTER}
            r={RING_RADIUS}
          />

          {completed ? (
            <circle
              className="focus-completed-ring"
              cx={VIEW_CENTER}
              cy={VIEW_CENTER}
              r={RING_RADIUS}
            />
          ) : clamped > 0 ? (
            <g>
              <circle
                className="focus-progress-arc"
                cx={VIEW_CENTER}
                cy={VIEW_CENTER}
                r={RING_RADIUS}
                strokeDasharray={RING_CIRCUMFERENCE}
                strokeDashoffset={dashOffset}
                transform={`rotate(-90 ${VIEW_CENTER} ${VIEW_CENTER})`}
              />
              {/* 头部闪烁彩色半透明小光圈（跟随当前剩余进度末端） */}
              <g transform={`translate(${tipX.toFixed(2)} ${tipY.toFixed(2)})`}>
                <circle
                  className="focus-halo-aura"
                  cx="0"
                  cy="0"
                  r={running ? 11.2 : 5.6}
                  fill={`url(#${haloAuraGradId})`}
                />
                {running ? (
                  <>
                    <circle
                      className="focus-halo-ripple"
                      cx="0"
                      cy="0"
                      r="5.2"
                      stroke={`url(#${haloRingGradId})`}
                    />
                    <circle
                      className="focus-halo-ripple focus-halo-ripple-delay"
                      cx="0"
                      cy="0"
                      r="5.2"
                      stroke={`url(#${haloRingGradId})`}
                    />
                    <g className="focus-halo-spin">
                      <circle
                        className="focus-halo-ring"
                        cx="0"
                        cy="0"
                        r="5.8"
                        stroke={`url(#${haloRingGradId})`}
                      />
                    </g>
                    <circle className="focus-halo-core" cx="0" cy="0" r="2.5" />
                  </>
                ) : (
                  <>
                    <circle
                      className="focus-halo-paused-ring"
                      cx="0"
                      cy="0"
                      r="5.0"
                      stroke={`url(#${haloRingGradId})`}
                    />
                    <circle className="focus-halo-paused-core" cx="0" cy="0" r="2.4" />
                  </>
                )}
              </g>
            </g>
          ) : null}
        </svg>
      )}
    </span>
  );
}
