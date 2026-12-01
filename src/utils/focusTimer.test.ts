import assert from "node:assert/strict";
import {
  acknowledgeFocusCompletion,
  createIdleFocusState,
  FOCUS_MAX_MINUTES,
  FOCUS_MIN_MINUTES,
  focusProgressRatio,
  formatFocusTime,
  parseFocusMinutes,
  pauseFocusTimer,
  resumeFocusTimer,
  startFocusTimer,
  stopFocusTimer,
  tickFocusTimer,
} from "./focusTimer.ts";

assert.equal(parseFocusMinutes("25"), 25);
assert.equal(parseFocusMinutes(String(FOCUS_MIN_MINUTES)), FOCUS_MIN_MINUTES);
assert.equal(parseFocusMinutes(String(FOCUS_MAX_MINUTES)), FOCUS_MAX_MINUTES);
assert.equal(parseFocusMinutes("0"), null);
assert.equal(parseFocusMinutes("181"), null);
assert.equal(parseFocusMinutes("12.5"), null);
assert.equal(parseFocusMinutes("abc"), null);
assert.equal(parseFocusMinutes(""), null);

assert.equal(formatFocusTime(0), "00:00");
assert.equal(formatFocusTime(65), "01:05");
assert.equal(formatFocusTime(1500), "25:00");
assert.equal(formatFocusTime(3900), "1:05:00");

const start = startFocusTimer(25, 1_000_000);
assert.ok(start);
assert.equal(start.status, "running");
assert.equal(start.totalSeconds, 1500);
assert.equal(start.remainingSeconds, 1500);
assert.equal(focusProgressRatio(start), 1);

const after5Min = tickFocusTimer(start, 1_000_000 + 300_000);
assert.equal(after5Min.status, "running");
assert.equal(after5Min.remainingSeconds, 1200);
assert.equal(focusProgressRatio(after5Min), 0.8);

const paused = pauseFocusTimer(after5Min, 1_000_000 + 300_400);
assert.equal(paused.status, "paused");
assert.equal(paused.remainingSeconds, 1200);
assert.equal(paused.endsAtMs, null);

const resumed = resumeFocusTimer(paused, 2_000_000);
assert.equal(resumed.status, "running");
assert.equal(resumed.endsAtMs, 2_000_000 + 1_200_000);

const completed = tickFocusTimer(resumed, 2_000_000 + 1_200_000);
assert.equal(completed.status, "completed");
assert.equal(completed.remainingSeconds, 0);
assert.equal(focusProgressRatio(completed), 1);

assert.deepEqual(acknowledgeFocusCompletion(completed), createIdleFocusState());
assert.deepEqual(stopFocusTimer(), createIdleFocusState());
assert.equal(focusProgressRatio(createIdleFocusState()), 0);

console.log("focusTimer tests passed");
