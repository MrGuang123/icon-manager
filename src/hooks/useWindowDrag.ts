import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState, type PointerEvent } from "react";
import { catalogError } from "../catalog";

type DockPosition = { centerX: number; bottomY: number };
type BallPointer = { pointerId: number; x: number; y: number; moved: boolean };

const CLICK_THRESHOLD = 6;
const FIRST_POLL_MS = 150;
const POLL_INTERVAL_MS = 120;

type UseWindowDragOptions = {
  onFeedback: (message: string | null) => void;
  onBallClick: () => void;
};

export function useWindowDrag({ onFeedback, onBallClick }: UseWindowDragOptions) {
  const [windowMoving, setWindowMoving] = useState(false);
  const movingRef = useRef(false);
  const moveTimerRef = useRef<number | undefined>(undefined);
  const mountedRef = useRef(true);
  const ballDragRef = useRef<BallPointer | null>(null);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      window.clearTimeout(moveTimerRef.current);
    };
  }, []);

  const beginDragSession = useCallback((clearFeedback: boolean) => {
    if (movingRef.current) return;
    movingRef.current = true;
    setWindowMoving(true);
    if (clearFeedback) onFeedback(null);

    const stopMoving = (error?: unknown) => {
      window.clearTimeout(moveTimerRef.current);
      moveTimerRef.current = undefined;
      movingRef.current = false;
      if (!mountedRef.current) return;
      setWindowMoving(false);
      if (error !== undefined) onFeedback(catalogError(error).message);
    };

    void (async () => {
      try {
        const start = await invoke<DockPosition>("begin_dock_drag");
        if (!mountedRef.current) return;
        const checkRelease = async () => {
          try {
            if (await invoke<boolean>("finish_dock_drag", { start })) {
              stopMoving();
            } else if (mountedRef.current) {
              moveTimerRef.current = window.setTimeout(() => void checkRelease(), POLL_INTERVAL_MS);
            }
          } catch (error) {
            stopMoving(error);
          }
        };
        moveTimerRef.current = window.setTimeout(() => void checkRelease(), FIRST_POLL_MS);
      } catch (error) {
        stopMoving(error);
      }
    })();
  }, [onFeedback]);

  const startWindowDrag = useCallback((event: PointerEvent<HTMLElement>) => {
    if (event.button !== 0 || event.ctrlKey || movingRef.current) return;
    beginDragSession(true);
  }, [beginDragSession]);

  const onBallPointerDown = useCallback((event: PointerEvent<HTMLButtonElement>) => {
    if (event.button !== 0 || event.ctrlKey) return;
    ballDragRef.current = { pointerId: event.pointerId, x: event.clientX, y: event.clientY, moved: false };
    event.currentTarget.setPointerCapture(event.pointerId);
  }, []);

  const onBallPointerMove = useCallback((event: PointerEvent<HTMLButtonElement>) => {
    const current = ballDragRef.current;
    if (!current || current.pointerId !== event.pointerId || current.moved) return;
    if (Math.hypot(event.clientX - current.x, event.clientY - current.y) < CLICK_THRESHOLD) return;
    current.moved = true;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    beginDragSession(false);
  }, [beginDragSession]);

  const onBallPointerUp = useCallback((event: PointerEvent<HTMLButtonElement>) => {
    const current = ballDragRef.current;
    if (!current || current.pointerId !== event.pointerId) return;
    ballDragRef.current = null;
    if (!current.moved) {
      onBallClick();
    }
  }, [onBallClick]);

  const onBallPointerCancel = useCallback((event: PointerEvent<HTMLButtonElement>) => {
    if (ballDragRef.current?.pointerId === event.pointerId) {
      ballDragRef.current = null;
    }
  }, []);

  return {
    windowMoving,
    movingRef,
    startWindowDrag,
    ballPointerHandlers: {
      onPointerDown: onBallPointerDown,
      onPointerMove: onBallPointerMove,
      onPointerUp: onBallPointerUp,
      onPointerCancel: onBallPointerCancel,
    },
  };
}
