import assert from "node:assert/strict";
import {
  computeDownloadPercent,
  formatByteProgress,
  formatReleaseDate,
  formatReleaseNotes,
  formatUpdaterError,
} from "./updaterState.ts";

// computeDownloadPercent
assert.equal(computeDownloadPercent(0, null), null);
assert.equal(computeDownloadPercent(1024, 0), null);
assert.equal(computeDownloadPercent(-10, 100), null);
assert.equal(computeDownloadPercent(50, 100), 50);
assert.equal(computeDownloadPercent(150, 100), 100);

// formatByteProgress
assert.equal(formatByteProgress(2 * 1024 * 1024, 8 * 1024 * 1024), "2.0 MB / 8.0 MB");
assert.equal(formatByteProgress(3.5 * 1024 * 1024, null), "3.5 MB");

// formatReleaseDate
assert.equal(formatReleaseDate(undefined), null);
assert.equal(formatReleaseDate("  "), null);
assert.equal(formatReleaseDate("invalid-date"), null);
assert.equal(formatReleaseDate("2026-11-30T08:15:00Z"), "2026-11-30");

// formatReleaseNotes
assert.equal(formatReleaseNotes(undefined), null);
assert.equal(formatReleaseNotes(" \n "), null);
assert.equal(formatReleaseNotes("  Fix updater flow  \n"), "Fix updater flow");
const longNotes = "a".repeat(500);
const truncated = formatReleaseNotes(longNotes);
assert.ok(truncated && truncated.endsWith("...") && truncated.length <= 423);

// formatUpdaterError
assert.ok(formatUpdaterError("signature verification failed").includes("签名或公钥"));
assert.ok(formatUpdaterError(new Error("HTTP 404 Not Found")).includes("GitHub Release"));
assert.ok(formatUpdaterError("error sending request for url: timeout").includes("网络连接"));
assert.ok(formatUpdaterError("Read-only file system (os error 30)").includes("「应用程序」目录"));
assert.ok(formatUpdaterError({ message: "custom failure" }).includes("custom failure"));

console.log("updaterState tests passed");
