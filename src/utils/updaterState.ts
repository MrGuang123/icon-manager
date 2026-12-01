export type UpdaterInfo = {
  currentVersion: string;
  releasesUrl: string;
  updaterConfigured: boolean;
};

export type UpdatePhase =
  | "idle"
  | "checking"
  | "upToDate"
  | "available"
  | "downloading"
  | "readyToRestart"
  | "error";

export type UpdateDetails = {
  version: string;
  date: string | null;
  notes: string | null;
};

export type UpdateProgress = {
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number | null;
};

const MAX_NOTES_LENGTH = 420;

export function computeDownloadPercent(downloadedBytes: number, totalBytes: number | null): number | null {
  if (
    totalBytes === null
    || !Number.isFinite(totalBytes)
    || totalBytes <= 0
    || !Number.isFinite(downloadedBytes)
    || downloadedBytes < 0
  ) {
    return null;
  }
  const raw = Math.round((downloadedBytes / totalBytes) * 100);
  return Math.max(0, Math.min(100, raw));
}

function formatMegabytes(bytes: number): string {
  const safe = Math.max(0, Number.isFinite(bytes) ? bytes : 0);
  return `${(safe / (1024 * 1024)).toFixed(1)} MB`;
}

export function formatByteProgress(downloadedBytes: number, totalBytes: number | null): string {
  const downloadedText = formatMegabytes(downloadedBytes);
  if (totalBytes !== null && Number.isFinite(totalBytes) && totalBytes > 0) {
    return `${downloadedText} / ${formatMegabytes(totalBytes)}`;
  }
  return downloadedText;
}

export function formatReleaseDate(raw: string | undefined): string | null {
  if (!raw) return null;
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const parsed = new Date(trimmed);
  if (Number.isNaN(parsed.getTime())) return null;
  const year = parsed.getUTCFullYear();
  const month = String(parsed.getUTCMonth() + 1).padStart(2, "0");
  const day = String(parsed.getUTCDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

export function formatReleaseNotes(body: string | undefined): string | null {
  if (!body) return null;
  const trimmed = body.trim();
  if (!trimmed) return null;
  if (trimmed.length <= MAX_NOTES_LENGTH) return trimmed;
  return `${trimmed.slice(0, MAX_NOTES_LENGTH).trimEnd()}...`;
}

export function formatUpdaterError(error: unknown): string {
  const raw =
    typeof error === "string"
      ? error
      : error instanceof Error
        ? error.message
        : typeof error === "object" && error !== null && "message" in error && typeof (error as { message: unknown }).message === "string"
          ? (error as { message: string }).message
          : "更新过程中发生未知错误。";
  const lower = raw.toLowerCase();

  if (lower.includes("pubkey") || lower.includes("minisign") || lower.includes("signature") || lower.includes("decode")) {
    return "更新签名或公钥校验未通过，未能应用自动更新；您可点击下方按钮前往 GitHub Releases 下载 .dmg 覆盖安装。";
  }
  if (lower.includes("404") || lower.includes("not found") || lower.includes("release")) {
    return "暂未获取到 GitHub Release 更新清单（可能尚未发布新版），您可前往 GitHub Releases 页面查看或手动下载 .dmg。";
  }
  if (
    lower.includes("network")
    || lower.includes("timeout")
    || lower.includes("timed out")
    || lower.includes("connect")
    || lower.includes("dns")
    || lower.includes("failed to fetch")
    || lower.includes("error sending request")
  ) {
    return "连接 GitHub 检查或下载更新失败，请检查网络连接后重试，或点击下方按钮在浏览器下载 .dmg。";
  }
  if (
    lower.includes("permission")
    || lower.includes("read-only")
    || lower.includes("readonly")
    || lower.includes("erofs")
    || lower.includes("translocation")
    || lower.includes("operation not permitted")
  ) {
    return "当前运行位置无法直接覆盖更新（请确认已将 Icon Manager.app 移至「应用程序」目录而非直接在 .dmg 镜像中运行），建议点击下方按钮前往 GitHub 下载 .dmg 手动替换。";
  }
  return `检查或安装更新失败：${raw}（可点击下方按钮前往 GitHub 下载 .dmg 覆盖安装）`;
}
