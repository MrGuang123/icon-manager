export type FocusTimerStatus = "idle" | "running" | "paused" | "completed";

export const FOCUS_PRESET_MINUTES = [25, 45, 60] as const;
export const FOCUS_MIN_MINUTES = 1;
export const FOCUS_MAX_MINUTES = 180;
export const EYE_CARE_REMINDER = "专注结束，起身眺望远方、喝口水休息一下";

export type FocusTimerState = {
  status: FocusTimerStatus;
  totalSeconds: number;
  remainingSeconds: number;
  endsAtMs: number | null;
};

export function createIdleFocusState(): FocusTimerState {
  return {
    status: "idle",
    totalSeconds: 0,
    remainingSeconds: 0,
    endsAtMs: null,
  };
}

export function parseFocusMinutes(raw: string | number): number | null {
  const num = typeof raw === "number" ? raw : Number(raw.trim());
  if (!Number.isInteger(num) || num < FOCUS_MIN_MINUTES || num > FOCUS_MAX_MINUTES) {
    return null;
  }
  return num;
}

export function startFocusTimer(minutes: number, nowMs: number): FocusTimerState | null {
  const valid = parseFocusMinutes(minutes);
  if (valid === null) return null;
  const totalSeconds = valid * 60;
  return {
    status: "running",
    totalSeconds,
    remainingSeconds: totalSeconds,
    endsAtMs: nowMs + totalSeconds * 1000,
  };
}

export function tickFocusTimer(state: FocusTimerState, nowMs: number): FocusTimerState {
  if (state.status !== "running" || state.endsAtMs === null) return state;
  const remainingSeconds = Math.max(0, Math.ceil((state.endsAtMs - nowMs) / 1000));
  if (remainingSeconds <= 0) {
    return {
      status: "completed",
      totalSeconds: state.totalSeconds,
      remainingSeconds: 0,
      endsAtMs: null,
    };
  }
  if (remainingSeconds === state.remainingSeconds) return state;
  return { ...state, remainingSeconds };
}

export function pauseFocusTimer(state: FocusTimerState, nowMs: number): FocusTimerState {
  if (state.status !== "running") return state;
  const ticked = tickFocusTimer(state, nowMs);
  if (ticked.status === "completed") return ticked;
  return {
    status: "paused",
    totalSeconds: ticked.totalSeconds,
    remainingSeconds: ticked.remainingSeconds,
    endsAtMs: null,
  };
}

export function resumeFocusTimer(state: FocusTimerState, nowMs: number): FocusTimerState {
  if (state.status !== "paused") return state;
  const remaining = Math.max(1, state.remainingSeconds);
  return {
    status: "running",
    totalSeconds: state.totalSeconds,
    remainingSeconds: remaining,
    endsAtMs: nowMs + remaining * 1000,
  };
}

export function stopFocusTimer(): FocusTimerState {
  return createIdleFocusState();
}

export function acknowledgeFocusCompletion(state: FocusTimerState): FocusTimerState {
  return state.status === "completed" ? createIdleFocusState() : state;
}

export function formatFocusTime(seconds: number): string {
  const clamped = Math.max(0, Math.floor(Number.isFinite(seconds) ? seconds : 0));
  const hours = Math.floor(clamped / 3600);
  const mins = Math.floor((clamped % 3600) / 60);
  const secs = clamped % 60;
  const pad = (value: number) => String(value).padStart(2, "0");
  if (hours > 0) {
    return `${hours}:${pad(mins)}:${pad(secs)}`;
  }
  return `${pad(mins)}:${pad(secs)}`;
}

export function focusProgressRatio(state: FocusTimerState): number {
  if (state.status === "idle" || state.totalSeconds <= 0) return 0;
  if (state.status === "completed") return 1;
  return Math.max(0, Math.min(1, state.remainingSeconds / state.totalSeconds));
}
