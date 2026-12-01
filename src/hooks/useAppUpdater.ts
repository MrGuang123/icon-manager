import { invoke } from "@tauri-apps/api/core";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { useCallback, useEffect, useRef, useState } from "react";
import { catalogError } from "../catalog";
import { GITHUB_RELEASES_URL } from "../utils/releaseLinks";
import {
  computeDownloadPercent,
  formatReleaseDate,
  formatReleaseNotes,
  formatUpdaterError,
  type UpdateDetails,
  type UpdatePhase,
  type UpdateProgress,
  type UpdaterInfo,
} from "../utils/updaterState";

export type AppUpdaterController = {
  info: UpdaterInfo;
  phase: UpdatePhase;
  details: UpdateDetails | null;
  progress: UpdateProgress | null;
  error: string | null;
  checkForUpdates: () => Promise<void>;
  installUpdate: () => Promise<void>;
  restartToApply: () => Promise<void>;
  openReleasesPage: () => Promise<void>;
};

const DEFAULT_UPDATER_INFO: UpdaterInfo = {
  currentVersion: "1.0.0",
  releasesUrl: GITHUB_RELEASES_URL,
  updaterConfigured: false,
};

export function useAppUpdater(): AppUpdaterController {
  const [info, setInfo] = useState<UpdaterInfo>(DEFAULT_UPDATER_INFO);
  const [phase, setPhase] = useState<UpdatePhase>("idle");
  const [details, setDetails] = useState<UpdateDetails | null>(null);
  const [progress, setProgress] = useState<UpdateProgress | null>(null);
  const [error, setError] = useState<string | null>(null);

  const pendingUpdateRef = useRef<Update | null>(null);
  const mountedRef = useRef(true);

  const releasePendingUpdate = useCallback(() => {
    const previous = pendingUpdateRef.current;
    pendingUpdateRef.current = null;
    if (previous) {
      void previous.close().catch(() => {});
    }
  }, []);

  useEffect(() => {
    mountedRef.current = true;
    invoke<UpdaterInfo>("get_updater_info")
      .then((loaded) => {
        if (mountedRef.current) setInfo(loaded);
      })
      .catch(() => {});

    return () => {
      mountedRef.current = false;
      releasePendingUpdate();
    };
  }, [releasePendingUpdate]);

  const checkForUpdates = useCallback(async () => {
    if (phase === "checking" || phase === "downloading") return;
    setError(null);
    setProgress(null);

    if (!info.updaterConfigured) {
      releasePendingUpdate();
      setDetails(null);
      setPhase("error");
      setError("尚未配置更新公钥（TAURI_UPDATER_PUBKEY），暂无法执行应用内热升级；您仍可点击下方按钮前往 GitHub Releases 手动下载新版本。");
      return;
    }

    setPhase("checking");
    releasePendingUpdate();
    setDetails(null);

    try {
      const update = await check();
      if (!mountedRef.current) {
        if (update) void update.close().catch(() => {});
        return;
      }
      if (!update) {
        setPhase("upToDate");
        return;
      }
      pendingUpdateRef.current = update;
      setDetails({
        version: update.version,
        date: formatReleaseDate(update.date),
        notes: formatReleaseNotes(update.body),
      });
      setPhase("available");
    } catch (err) {
      if (!mountedRef.current) return;
      setPhase("error");
      setError(formatUpdaterError(err));
    }
  }, [info.updaterConfigured, phase, releasePendingUpdate]);

  const installUpdate = useCallback(async () => {
    const update = pendingUpdateRef.current;
    if (!update || phase === "downloading" || phase === "checking") return;
    setError(null);
    setPhase("downloading");
    let downloadedBytes = 0;
    let totalBytes: number | null = null;
    setProgress({ downloadedBytes: 0, totalBytes: null, percent: null });

    try {
      await update.downloadAndInstall((event) => {
        if (!mountedRef.current) return;
        if (event.event === "Started") {
          totalBytes = typeof event.data.contentLength === "number" && event.data.contentLength > 0
            ? event.data.contentLength
            : null;
          downloadedBytes = 0;
          setProgress({
            downloadedBytes,
            totalBytes,
            percent: computeDownloadPercent(downloadedBytes, totalBytes),
          });
        } else if (event.event === "Progress") {
          downloadedBytes += event.data.chunkLength;
          setProgress({
            downloadedBytes,
            totalBytes,
            percent: computeDownloadPercent(downloadedBytes, totalBytes),
          });
        } else if (event.event === "Finished") {
          setProgress({
            downloadedBytes,
            totalBytes,
            percent: 100,
          });
        }
      });

      if (!mountedRef.current) return;
      releasePendingUpdate();
      setPhase("readyToRestart");
    } catch (err) {
      if (!mountedRef.current) return;
      setPhase("error");
      setError(formatUpdaterError(err));
    }
  }, [phase, releasePendingUpdate]);

  const restartToApply = useCallback(async () => {
    try {
      await relaunch();
    } catch (err) {
      if (!mountedRef.current) return;
      setPhase("error");
      setError(formatUpdaterError(err));
    }
  }, []);

  const openReleasesPage = useCallback(async () => {
    try {
      await invoke("open_release_page");
    } catch (err) {
      if (!mountedRef.current) return;
      setError(catalogError(err).message);
    }
  }, []);

  return {
    info,
    phase,
    details,
    progress,
    error,
    checkForUpdates,
    installUpdate,
    restartToApply,
    openReleasesPage,
  };
}
