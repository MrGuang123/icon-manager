import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { catalogError, listManagedApps } from "../catalog";
import type { AppEntry } from "../types/models";

export type RunningState = "running" | "notRunning" | "unknown";

export function useDockApps() {
  const [apps, setApps] = useState<AppEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [running, setRunning] = useState<Record<string, RunningState>>({});

  const catalogRequest = useRef(0);
  const runningRequest = useRef(0);

  const refreshRunning = useCallback(async () => {
    const request = ++runningRequest.current;
    try {
      const statuses = await invoke<{ appId: string; status: RunningState }[]>("dock_running_apps");
      if (request === runningRequest.current) {
        setRunning(Object.fromEntries(statuses.map(({ appId, status }) => [appId, status])));
      }
    } catch {
      if (request === runningRequest.current) setRunning({});
    }
  }, []);

  const reload = useCallback(async () => {
    const request = ++catalogRequest.current;
    try {
      const next = await listManagedApps();
      if (request !== catalogRequest.current) return;
      setApps(next);
      setLoadError(null);
    } catch (error) {
      if (request === catalogRequest.current) setLoadError(catalogError(error).message);
    } finally {
      if (request === catalogRequest.current) {
        setLoading(false);
        void refreshRunning();
      }
    }
  }, [refreshRunning]);

  useEffect(() => {
    let active = true;
    const subscription = listen("dock-running-changed", () => {
      if (active) void refreshRunning();
    });
    void subscription.catch(() => {}).then(() => {
      if (active) void reload();
    });
    return () => {
      active = false;
      catalogRequest.current += 1;
      runningRequest.current += 1;
      void subscription.then((unlisten) => unlisten()).catch(() => {});
    };
  }, [reload, refreshRunning]);

  return { apps, setApps, loading, loadError, running, reload };
}
