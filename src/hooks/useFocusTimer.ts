import { useCallback, useEffect, useState } from "react";
import {
  acknowledgeFocusCompletion,
  createIdleFocusState,
  focusProgressRatio,
  formatFocusTime,
  pauseFocusTimer,
  resumeFocusTimer,
  startFocusTimer,
  stopFocusTimer,
  tickFocusTimer,
  type FocusTimerState,
} from "../utils/focusTimer";

export type FocusTimerController = {
  state: FocusTimerState;
  progress: number;
  formattedRemaining: string;
  start: (minutes: number) => boolean;
  pause: () => void;
  resume: () => void;
  togglePause: () => void;
  stop: () => void;
  acknowledge: () => void;
};

export function useFocusTimer(): FocusTimerController {
  const [state, setState] = useState<FocusTimerState>(createIdleFocusState);

  useEffect(() => {
    if (state.status !== "running") return;
    const interval = window.setInterval(() => {
      setState((current) => tickFocusTimer(current, Date.now()));
    }, 1000);
    return () => {
      window.clearInterval(interval);
    };
  }, [state.status]);

  const start = useCallback((minutes: number) => {
    const next = startFocusTimer(minutes, Date.now());
    if (!next) return false;
    setState(next);
    return true;
  }, []);

  const pause = useCallback(() => {
    setState((current) => pauseFocusTimer(current, Date.now()));
  }, []);

  const resume = useCallback(() => {
    setState((current) => resumeFocusTimer(current, Date.now()));
  }, []);

  const togglePause = useCallback(() => {
    const now = Date.now();
    setState((current) => {
      if (current.status === "running") return pauseFocusTimer(current, now);
      if (current.status === "paused") return resumeFocusTimer(current, now);
      return current;
    });
  }, []);

  const stop = useCallback(() => {
    setState(stopFocusTimer());
  }, []);

  const acknowledge = useCallback(() => {
    setState((current) => acknowledgeFocusCompletion(current));
  }, []);

  return {
    state,
    progress: focusProgressRatio(state),
    formattedRemaining: formatFocusTime(state.remainingSeconds),
    start,
    pause,
    resume,
    togglePause,
    stop,
    acknowledge,
  };
}
