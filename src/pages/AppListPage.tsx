import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useImperativeHandle, useState, type Ref } from "react";
import {
  addManagedIcon,
  applyAllManagedIcons,
  applyManagedIcon,
  catalogError,
  checkManagedAppVersions,
  clearManagedIconSelection,
  deleteManagedIcon,
  describeManagedApp,
  dismissAppUpdateNotice,
  iconNameFromFile,
  isFinderApp,
  isSystemProtectedApp,
  managedAppSystemIcon,
  managedIconFaithfulPreview,
  pickManagedIcon,
  renameManagedIcon,
  restoreManagedIcon,
  selectManagedIcon,
  type AppMetadata,
  type AppVersionStatus,
  type BatchApplyResult,
  type BatchProgress,
} from "../catalog";
import { Button } from "../components/Button";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { DropOverlay } from "../components/DropOverlay";
import { FeedbackBanner, type Feedback } from "../components/FeedbackBanner";
import { IconPreviewModal, paddingAssessment } from "../components/IconPreviewModal";
import {
  CheckCircleIcon,
  CheckIcon,
  ChevronDownIcon,
  ImageIcon,
  LayersIcon,
  PencilIcon,
  PlusIcon,
  SearchIcon,
  TrashIcon,
  XIcon,
  ZoomInIcon,
} from "../components/Icons";
import { fileNameFromPath, isAppPath, isIconPath, useFileDrop } from "../hooks/useFileDrop";
import type { AppEntry, IconEntry } from "../types/models";

type AppListPageProps = {
  activityRef?: Ref<boolean>;
  apps: AppEntry[];
  loading: boolean;
  loadError: string | null;
  onRetry: () => void;
  onCreate: () => void;
  onCreateWithApp: (app: AppMetadata) => void;
  onEdit: (appId: string) => void;
  onDelete: (app: AppEntry) => void;
  onChanged: () => Promise<void>;
};

type ConfirmState =
  | { kind: "restore"; app: AppEntry }
  | { kind: "batch"; selectedIds: string[] }
  | { kind: "delete-icon"; app: AppEntry; icon: IconEntry };

type FilterMode = "all" | "pending" | "updated" | "idle";

type BusyAction = "apply" | "restore" | "add" | "icon";

function hasPendingIconChange(app: AppEntry): boolean {
  return !isSystemProtectedApp(app) && Boolean(app.selectedIconId && app.selectedIconId !== app.lastAppliedIconId);
}

export function AppListPage({
  activityRef,
  apps,
  loading,
  loadError,
  onRetry,
  onCreate,
  onCreateWithApp,
  onEdit,
  onDelete,
  onChanged,
}: AppListPageProps) {
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const [feedback, setFeedback] = useState<Feedback | null>(null);
  const [busyAppId, setBusyAppId] = useState<string | null>(null);
  const [busyAction, setBusyAction] = useState<BusyAction | null>(null);
  const [batching, setBatching] = useState(false);
  const [batchProgress, setBatchProgress] = useState<BatchProgress | null>(null);
  const [batchResult, setBatchResult] = useState<BatchApplyResult | null>(null);
  const [confirm, setConfirm] = useState<ConfirmState | null>(null);
  const [iconRevision, setIconRevision] = useState(0);
  const [previewModal, setPreviewModal] = useState<{
    appId: string;
    iconId: string;
    iconName: string;
  } | null>(null);
  const [searchQuery, setSearchQuery] = useState("");
  const [filterMode, setFilterMode] = useState<FilterMode>("all");
  const [versionStatuses, setVersionStatuses] = useState<AppVersionStatus[]>([]);

  const refreshVersions = useCallback(async () => {
    try {
      const next = await checkManagedAppVersions();
      setVersionStatuses(next);
    } catch {
      // Version check is best-effort and never blocks icon management.
    }
  }, []);

  useEffect(() => {
    void refreshVersions();
  }, [apps, refreshVersions]);

  const controlsBusy = busyAppId !== null || batching;
  const orderedApps = [
    ...apps.filter((app) => app.isSelf),
    ...apps.filter((app) => !app.isSelf),
  ];
  const normalizedQuery = searchQuery.trim().toLowerCase();
  const versionMap = new Map(versionStatuses.map((item) => [item.appId, item]));
  const updatedAppIds = new Set(
    versionStatuses.filter((item) => item.mayHaveUpdated).map((item) => item.appId),
  );
  const filterCounts = {
    all: orderedApps.length,
    pending: orderedApps.filter(hasPendingIconChange).length,
    updated: orderedApps.filter((app) => updatedAppIds.has(app.id)).length,
    idle: orderedApps.filter((app) => !app.selectedIconId).length,
  };
  const filteredApps = orderedApps.filter((app) => {
    if (filterMode === "pending" && !hasPendingIconChange(app)) return false;
    if (filterMode === "updated" && !updatedAppIds.has(app.id)) return false;
    if (filterMode === "idle" && app.selectedIconId) return false;
    if (normalizedQuery) {
      const matchName = app.name.toLowerCase().includes(normalizedQuery);
      const matchBundle = app.bundleId?.toLowerCase().includes(normalizedQuery) ?? false;
      if (!matchName && !matchBundle) return false;
    }
    return true;
  });
  const expandedApp = filteredApps.find((app) => app.id === expandedId) ?? null;

  const { dragging, kinds } = useFileDrop(
    (paths) => void handleDrop(paths),
    !controlsBusy && confirm === null,
  );
  useImperativeHandle(activityRef, () => controlsBusy || dragging || confirm !== null || previewModal !== null);

  function toggle(appId: string) {
    setExpandedId((current) => (current === appId ? null : appId));
  }

  async function chooseIcon(app: AppEntry, icon: IconEntry) {
    if (app.selectedIconId === icon.id || controlsBusy) {
      return;
    }
    setBusyAppId(app.id);
    setFeedback(null);
    try {
      await selectManagedIcon(app.id, icon.id);
      await onChanged();
      setFeedback({
        tone: isSystemProtectedApp(app) ? "success" : "info",
        message: isSystemProtectedApp(app)
          ? `已切换为「${icon.name}」，已在自有程序坞中生效（不修改系统图标）。`
          : `已选中「${icon.name}」。点击「应用」后才会修改系统图标。`,
      });
    } catch (error) {
      setFeedback({ tone: "error", message: catalogError(error).message });
    } finally {
      setBusyAppId(null);
      setBusyAction(null);
    }
  }

  async function useDefaultForDockOnly(app: AppEntry) {
    if (!app.selectedIconId || controlsBusy) {
      return;
    }
    setBusyAppId(app.id);
    setBusyAction("restore");
    setFeedback(null);
    try {
      await clearManagedIconSelection(app.id);
      await onChanged();
      setIconRevision((revision) => revision + 1);
      setFeedback({ tone: "success", message: "已切换为系统默认图标（仅影响自有程序坞）。" });
    } catch (error) {
      setFeedback({ tone: "error", message: catalogError(error).message });
    } finally {
      setBusyAppId(null);
      setBusyAction(null);
    }
  }

  async function applySelected(app: AppEntry) {
    setBusyAppId(app.id);
    setBusyAction("apply");
    setFeedback(null);
    try {
      const result = await applyManagedIcon(app.id);
      setFeedback({ tone: "success", message: result.message });
      await onChanged();
    } catch (error) {
      setFeedback({ tone: "error", message: catalogError(error).message });
    } finally {
      setBusyAppId(null);
      setBusyAction(null);
    }
  }

  async function restoreDefault(app: AppEntry) {
    setBusyAppId(app.id);
    setBusyAction("restore");
    setFeedback(null);
    try {
      const result = await restoreManagedIcon(app.id);
      setFeedback({ tone: "success", message: result.message });
      await onChanged();
      setIconRevision((revision) => revision + 1);
    } catch (error) {
      setFeedback({ tone: "error", message: catalogError(error).message });
    } finally {
      setBusyAppId(null);
      setBusyAction(null);
    }
  }

  async function applyAll(selectedAppIds: string[]) {
    if (batching || busyAppId !== null || selectedAppIds.length === 0) {
      return;
    }
    setBatching(true);
    setBatchResult(null);
    setBatchProgress(null);
    setFeedback(null);
    let unlisten: (() => void) | null = null;
    try {
      unlisten = await listen<BatchProgress>("batch-apply-progress", (event) => {
        setBatchProgress(event.payload);
      });
      const result = await applyAllManagedIcons(selectedAppIds);
      setBatchResult(result);
      setBatchProgress(null);
      await onChanged();
    } catch (error) {
      setFeedback({ tone: "error", message: catalogError(error).message });
    } finally {
      unlisten?.();
      setBatching(false);
    }
  }

  async function dismissUpdateForApp(app: AppEntry) {
    if (controlsBusy) return;
    setBusyAppId(app.id);
    setBusyAction("icon");
    setFeedback(null);
    try {
      await dismissAppUpdateNotice(app.id);
      await onChanged();
      await refreshVersions();
      setFeedback({ tone: "info", message: `已忽略「${app.name}」本次版本变更提醒。` });
    } catch (error) {
      setFeedback({ tone: "error", message: catalogError(error).message });
    } finally {
      setBusyAppId(null);
      setBusyAction(null);
    }
  }

  function openBatchConfirm(onlyUpdated: boolean) {
    const eligible = orderedApps.filter(
      (app) => app.selectedIconId !== null && !isSystemProtectedApp(app),
    );
    const defaultSelected = onlyUpdated
      ? eligible.filter((app) => updatedAppIds.has(app.id)).map((app) => app.id)
      : eligible.map((app) => app.id);
    setConfirm({ kind: "batch", selectedIds: defaultSelected });
  }

  async function addIcon(app: AppEntry) {
    setBusyAppId(app.id);
    setBusyAction("add");
    setFeedback(null);
    try {
      const selected = await pickManagedIcon();
      if (!selected) {
        return;
      }
      await addManagedIcon(app.id, selected.path, selected.name);
      await onChanged();
      if (selected.lowResolution) {
        setFeedback({
          tone: "info",
          message: `已添加图标「${selected.name}」（${selected.width}×${selected.height}），分辨率低于 512px，在 Finder 大图标下可能发糊。`,
        });
      } else {
        setFeedback({ tone: "success", message: `已添加图标「${selected.name}」。` });
      }
    } catch (error) {
      setFeedback({ tone: "error", message: catalogError(error).message });
    } finally {
      setBusyAppId(null);
      setBusyAction(null);
    }
  }

  async function addDroppedIcons(app: AppEntry, paths: string[]) {
    setBusyAppId(app.id);
    setBusyAction("add");
    setFeedback(null);
    let added = 0;
    const failures: string[] = [];
    try {
      for (const path of paths) {
        const name = iconNameFromFile(fileNameFromPath(path));
        try {
          await addManagedIcon(app.id, path, name);
          added += 1;
        } catch (error) {
          failures.push(`${name}：${catalogError(error).message}`);
        }
      }
      if (added > 0) {
        await onChanged();
      }
      if (failures.length > 0) {
        setFeedback({
          tone: "error",
          message: `已添加 ${added} 张，${failures.length} 张失败。${failures.join("；")}`,
        });
      } else {
        setFeedback({ tone: "success", message: `已向「${app.name}」添加 ${added} 张图标。` });
      }
    } finally {
      setBusyAppId(null);
      setBusyAction(null);
    }
  }

  async function handleDrop(paths: string[]) {
    const appPaths = paths.filter(isAppPath);
    const pngPaths = paths.filter(isIconPath);

    if (appPaths.length > 0) {
      try {
        const metadata = await describeManagedApp(appPaths[0]);
        onCreateWithApp(metadata);
      } catch (error) {
        setFeedback({ tone: "error", message: catalogError(error).message });
      }
      return;
    }

      if (pngPaths.length === 0) {
      if (appPaths.length === 0) {
        setFeedback({ tone: "info", message: "支持拖入 .app 应用包，以及 PNG / ICNS / JPG / WebP / HEIC / TIFF 图标。" });
      }
      return;
    }
    if (!expandedApp) {
      setFeedback({
        tone: "info",
        message: "请先展开一个应用，再把图标文件拖进窗口，图标会加入该应用的图标库。",
      });
      return;
    }
    await addDroppedIcons(expandedApp, pngPaths);
  }

  async function applySpecificIcon(app: AppEntry, icon: IconEntry) {
    if (controlsBusy) {
      return;
    }
    setBusyAppId(app.id);
    setBusyAction("apply");
    setFeedback(null);
    try {
      if (app.selectedIconId !== icon.id) {
        await selectManagedIcon(app.id, icon.id);
      }
      const result = await applyManagedIcon(app.id);
      setFeedback({ tone: "success", message: result.message });
      await onChanged();
    } catch (error) {
      setFeedback({ tone: "error", message: catalogError(error).message });
      await onChanged();
    } finally {
      setBusyAppId(null);
      setBusyAction(null);
    }
  }

  async function renameIconEntry(app: AppEntry, icon: IconEntry, nextName: string) {
    const trimmed = nextName.trim();
    if (!trimmed || trimmed === icon.name || controlsBusy) {
      return;
    }
    setBusyAppId(app.id);
    setBusyAction("icon");
    setFeedback(null);
    try {
      await renameManagedIcon(app.id, icon.id, trimmed);
      await onChanged();
      setFeedback({ tone: "success", message: `已将图标重命名为「${trimmed.slice(0, 40)}」。` });
    } catch (error) {
      setFeedback({ tone: "error", message: catalogError(error).message });
    } finally {
      setBusyAppId(null);
      setBusyAction(null);
    }
  }

  async function removeIconEntry(app: AppEntry, icon: IconEntry) {
    if (controlsBusy) {
      return;
    }
    setBusyAppId(app.id);
    setBusyAction("icon");
    setFeedback(null);
    try {
      await deleteManagedIcon(app.id, icon.id);
      await onChanged();
      setIconRevision((revision) => revision + 1);
      setFeedback({ tone: "success", message: `已删除图标「${icon.name}」。` });
    } catch (error) {
      setFeedback({ tone: "error", message: catalogError(error).message });
    } finally {
      setBusyAppId(null);
      setBusyAction(null);
    }
  }

  function requestDeleteIcon(app: AppEntry, icon: IconEntry) {
    if (controlsBusy) {
      return;
    }
    if (app.selectedIconId === icon.id || app.lastAppliedIconId === icon.id) {
      setConfirm({ kind: "delete-icon", app, icon });
      return;
    }
    void removeIconEntry(app, icon);
  }

  function runConfirmed() {
    const current = confirm;
    setConfirm(null);
    if (!current) {
      return;
    }
    if (current.kind === "restore") {
      void restoreDefault(current.app);
    } else if (current.kind === "delete-icon") {
      void removeIconEntry(current.app, current.icon);
    } else {
      void applyAll(current.selectedIds);
    }
  }

  const dropTitle =
    kinds.apps > 0
      ? "松开以新增应用"
      : `松开以添加 ${kinds.pngs} 张图标`;
  const dropDetail =
    kinds.apps > 0
      ? "将打开新增页面并自动填入这个 .app；图标文件可以在编辑页继续拖入。"
      : expandedApp
        ? `图标会加入「${expandedApp.name}」的图标库。`
        : "请先展开一个应用，图标文件才能加入图标库。";

  return (
    <main className="stage">
      <div className="page">
        <header className="page-header">
          <div className="min-w-0">
            <h1 className="page-title">应用图标</h1>
          </div>
          <div className="toolbar">
            <Button
              variant="primary"
              disabled={controlsBusy}
              onClick={onCreate}
              title="添加一个新的 .app 管理记录"
            >
              <PlusIcon width={15} height={15} />
              新增应用
            </Button>
            <Button
              variant="secondary"
              disabled={controlsBusy || apps.every((app) => !app.selectedIconId || isSystemProtectedApp(app))}
              title="选择并逐个应用已选中图标的应用"
              onClick={() => openBatchConfirm(false)}
            >
              {batching ? <span className="spinner" aria-hidden="true" /> : <LayersIcon width={15} height={15} />}
              {batching ? "正在批量应用…" : "全部应用"}
            </Button>
          </div>
        </header>

        <section className="panel" aria-label="已管理的应用" aria-busy={loading || controlsBusy}>
          <div className="panel-head">
            <div className="flex items-center gap-2">
              <h2 className="section-title">应用库</h2>
              <span className="count-badge">{apps.length}</span>
            </div>
            <span className="panel-meta">选择图标不会修改系统 · 应用后才生效</span>
          </div>

          {loadError ? (
            <FeedbackBanner
              feedback={{
                tone: "error",
                message: (
                  <div className="flex flex-wrap items-center gap-3">
                    <span className="min-w-0 flex-1">{loadError}</span>
                    <Button size="sm" variant="ghost" onClick={onRetry}>
                      重试
                    </Button>
                  </div>
                ),
              }}
            />
          ) : null}

          <FeedbackBanner feedback={feedback} onDismiss={() => setFeedback(null)} />

          {filterCounts.updated > 0 ? (
            <div className="update-summary-banner" role="status">
              <div className="min-w-0 flex-1">
                <p className="update-summary-title">
                  {filterCounts.updated} 个应用可能已更新，建议重新应用图标
                </p>
                <p className="hint-text">
                  系统更新应用后可能会重置自定义图标；可一键勾选这些应用重新应用或逐个忽略。
                </p>
              </div>
              <Button
                size="sm"
                variant="primary"
                disabled={controlsBusy}
                onClick={() => openBatchConfirm(true)}
              >
                查看并重新应用
              </Button>
            </div>
          ) : null}

          {apps.length > 0 ? (
            <div className="list-filters">
              <div className="list-search-wrap">
                <SearchIcon width={14} height={14} className="list-search-icon" />
                <input
                  type="search"
                  className="list-search-input"
                  value={searchQuery}
                  placeholder="搜索应用名称或 Bundle ID…"
                  aria-label="搜索应用名称或 Bundle ID"
                  onChange={(event) => setSearchQuery(event.currentTarget.value)}
                />
                {searchQuery ? (
                  <button
                    type="button"
                    className="list-search-clear"
                    aria-label="清空搜索"
                    title="清空搜索"
                    onClick={() => setSearchQuery("")}
                  >
                    <XIcon width={12} height={12} />
                  </button>
                ) : null}
              </div>
              <div className="filter-chips" role="tablist" aria-label="按状态筛选应用">
                {([
                  ["all", "全部", filterCounts.all],
                  ["pending", "待应用", filterCounts.pending],
                  ["updated", "应用已更新", filterCounts.updated],
                  ["idle", "未选图标", filterCounts.idle],
                ] as const).map(([value, label, count]) => (
                  <button
                    key={value}
                    type="button"
                    role="tab"
                    aria-selected={filterMode === value}
                    className={`filter-chip ${filterMode === value ? "is-active" : ""}`}
                    onClick={() => setFilterMode(value)}
                  >
                    <span>{label}</span>
                    <span className="filter-chip-count">{count}</span>
                  </button>
                ))}
              </div>
            </div>
          ) : null}

          {batching && batchProgress ? (
            <div
              className="progress-card"
              role="progressbar"
              aria-valuemin={0}
              aria-valuemax={batchProgress.total}
              aria-valuenow={batchProgress.completed}
              aria-valuetext={`正在处理 ${batchProgress.completed}/${batchProgress.total}：${batchProgress.appName}`}
            >
              <div className="flex items-center justify-between gap-3 text-sm">
                <span className="font-semibold">正在批量应用</span>
                <span className="font-mono text-xs text-muted">
                  {batchProgress.completed}/{batchProgress.total}
                </span>
              </div>
              <div className="progress-track">
                <div
                  className="progress-fill"
                  style={{
                    width: `${batchProgress.total > 0 ? (batchProgress.completed / batchProgress.total) * 100 : 0}%`,
                  }}
                />
              </div>
              <p className="mt-2 truncate text-xs text-muted">{batchProgress.appName}</p>
            </div>
          ) : null}

          {batchResult ? (
            <BatchResultCard result={batchResult} onDismiss={() => setBatchResult(null)} />
          ) : null}

          {loading && apps.length === 0 ? (
            <div className="space-y-3" aria-hidden="true">
              {[0, 1, 2].map((item) => (
                <div key={item} className="skeleton-row">
                  <span className="skeleton h-12 w-12 shrink-0 rounded-xl" />
                  <span className="min-w-0 flex-1 space-y-2">
                    <span className="skeleton block h-4 w-32 rounded-md" />
                    <span className="skeleton block h-3 w-52 max-w-full rounded-md" />
                  </span>
                  <span className="skeleton h-8 w-24 rounded-lg" />
                </div>
              ))}
            </div>
          ) : apps.length === 0 && !loadError ? (
            <div className="empty-state">
              <span className="empty-icon">
                <PlusIcon width={22} height={22} />
              </span>
              <h2 className="text-base font-semibold">还没有管理的应用</h2>
              <p className="empty-copy">
                选择一个 .app。有对应内置图标时会自动加入；也可以再拖入 PNG、ICNS、JPG、WebP、HEIC 或 TIFF。
              </p>
              <Button variant="primary" onClick={onCreate}>
                <PlusIcon width={15} height={15} />
                新增第一个应用
              </Button>
            </div>
          ) : filteredApps.length === 0 ? (
            <div className="empty-state">
              <span className="empty-icon">
                <SearchIcon width={22} height={22} />
              </span>
              <h2 className="text-base font-semibold">没有匹配的应用</h2>
              <p className="empty-copy">
                当前搜索或状态筛选条件下没有符合的应用记录。
              </p>
              <Button
                variant="secondary"
                onClick={() => {
                  setSearchQuery("");
                  setFilterMode("all");
                }}
              >
                重置筛选
              </Button>
            </div>
          ) : (
            <div className="space-y-3">
              {filteredApps.map((app) => {
                const expanded = expandedId === app.id;
                const devSelfMode = app.isSelf && !app.appPath;
                const systemProtected = !app.isSelf && isSystemProtectedApp(app);
                const finderApp = !app.isSelf && isFinderApp(app);
                const versionStatus = versionMap.get(app.id);
                const appMayHaveUpdated = Boolean(versionStatus?.mayHaveUpdated);
                return (
                  <article
                    key={app.id}
                    className={`app-row ${expanded ? "is-expanded" : ""}`}
                    onKeyDown={(event) => {
                      if (event.key === "Escape" && expanded) {
                        setExpandedId(null);
                      }
                    }}
                  >
                    <div className="app-head">
                      <button
                        type="button"
                        className="app-identity"
                        aria-expanded={expanded}
                        aria-controls={`icons-${app.id}`}
                        title={expanded ? "收起图标库" : "展开图标库"}
                        onClick={() => toggle(app.id)}
                      >
                        <RowIcon app={app} revision={iconRevision} />
                        <span className="min-w-0 flex-1 text-left">
                          <span className="app-name-row">
                            <span className="app-name">{app.name}</span>
                            {app.isSelf ? <span className="self-badge">本应用</span> : null}
                            {systemProtected ? (
                              <span
                                className="dock-only-badge"
                                title="受 macOS 系统保护，自定义图标仅在 Icon Manager 自有程序坞中生效"
                              >
                                仅程序坞
                              </span>
                            ) : null}
                          </span>
                          <span className="app-subline">
                            <AppStatus app={app} />
                            {appMayHaveUpdated ? (
                              <span
                                className="status-pill status-updated"
                                title={`上次应用时版本 ${versionStatus?.lastAppliedVersion ?? ""}，当前版本 ${versionStatus?.currentVersion ?? "未知"}，更新可能重置了自定义图标。`}
                              >
                                <span className="status-dot" aria-hidden="true" />
                                应用已更新 · 建议重新应用
                              </span>
                            ) : null}
                            <span className="app-state-text">
                              {devSelfMode
                                ? "开发模式：打包后将自动指向 Icon Manager.app"
                                : systemProtected
                                  ? "自定义图标仅在自有程序坞生效，不修改系统图标"
                                  : app.selectedIconId && app.lastAppliedIconId && app.selectedIconId !== app.lastAppliedIconId
                                    ? "已选新图标，点击「应用」后生效"
                                    : app.lastAppliedIconId
                                      ? "不代表系统当前一定仍在使用该图标"
                                      : app.selectedIconId
                                        ? "已选中，尚未应用到系统"
                                        : "尚未选择图标"}
                            </span>
                          </span>
                        </span>
                      </button>
                      <div className="app-actions">
                        {appMayHaveUpdated ? (
                          <button
                            type="button"
                            className="update-dismiss-btn"
                            disabled={controlsBusy}
                            title="仅将已记录版本号更新为当前版本，不修改系统图标"
                            onClick={() => void dismissUpdateForApp(app)}
                          >
                            忽略
                          </button>
                        ) : null}
                        {systemProtected ? (
                          app.selectedIconId ? (
                            <Button
                              size="sm"
                              variant="ghost"
                              disabled={controlsBusy}
                              title="恢复在自有程序坞中显示系统默认图标"
                              onClick={() => void useDefaultForDockOnly(app)}
                            >
                              {busyAppId === app.id && busyAction === "restore" ? "切换中…" : "使用默认"}
                            </Button>
                          ) : null
                        ) : (
                          <>
                            <Button
                              size="sm"
                              variant="ghost"
                              disabled={controlsBusy}
                              title="清除本工具设置的图标，恢复应用自带图标"
                              onClick={() => setConfirm({ kind: "restore", app })}
                            >
                              {busyAppId === app.id && busyAction === "restore" ? "正在恢复…" : "恢复"}
                            </Button>
                            <Button
                              size="sm"
                              variant={hasPendingIconChange(app) ? "primary" : "secondary"}
                              disabled={controlsBusy || !app.selectedIconId}
                              title={
                                hasPendingIconChange(app)
                                  ? "把新选中的图标应用到系统"
                                  : app.selectedIconId
                                    ? "把选中的图标应用到系统"
                                    : "请先展开并选中一张图标"
                              }
                              onClick={() => void applySelected(app)}
                            >
                              {busyAppId === app.id && busyAction === "apply" ? "正在应用…" : "应用"}
                            </Button>
                          </>
                        )}
                        <Button
                          size="icon-sm"
                          variant="ghost"
                          aria-expanded={expanded}
                          aria-controls={`icons-${app.id}`}
                          aria-label={expanded ? `收起 ${app.name} 的图标库` : `展开 ${app.name} 的图标库`}
                          title={expanded ? "收起" : "展开"}
                          onClick={() => toggle(app.id)}
                        >
                          <ChevronDownIcon
                            width={16}
                            height={16}
                            className={`chevron ${expanded ? "is-open" : ""}`}
                          />
                        </Button>
                      </div>
                    </div>

                    <div className={`accordion ${expanded ? "is-open" : ""}`}>
                      <div className="accordion-clip">
                        <div
                          id={`icons-${app.id}`}
                          className="accordion-body"
                          aria-hidden={!expanded}
                          inert={!expanded}
                        >
                          <div className="flex flex-wrap items-center justify-between gap-2">
                            <div className="flex items-center gap-2">
                              <span className="mini-label">图标库</span>
                              <span className="count-badge count-badge-sm">{app.icons.length}</span>
                            </div>
                            <p className="hint-text">
                              {systemProtected
                                ? "点击缩略图即在自有程序坞中生效，不会修改系统图标。"
                                : "点击缩略图只会选中，不会修改系统。"}
                            </p>
                          </div>

                          {app.icons.length === 0 ? (
                            <div className="icon-empty">
                              <ImageIcon width={20} height={20} />
                              <p>这个应用还没有图标。</p>
                              <p className="hint-text">拖入图片或 ICNS，或点击下方的「添加图标」。</p>
                            </div>
                          ) : (
                            <div
                              className="icon-grid"
                              role="radiogroup"
                              aria-label={`${app.name} 的图标`}
                            >
                              {app.icons.map((icon) => (
                                <IconChoice
                                  key={icon.id}
                                  appId={app.id}
                                  icon={icon}
                                  selected={app.selectedIconId === icon.id}
                                  applied={!systemProtected && app.lastAppliedIconId === icon.id}
                                  dockOnly={systemProtected}
                                  disabled={controlsBusy}
                                  active={expanded}
                                  onSelect={() => void chooseIcon(app, icon)}
                                  onPreview={() =>
                                    setPreviewModal({
                                      appId: app.id,
                                      iconId: icon.id,
                                      iconName: icon.name,
                                    })
                                  }
                                  onApply={() => void applySpecificIcon(app, icon)}
                                  onRename={(nextName) => void renameIconEntry(app, icon, nextName)}
                                  onDelete={() => requestDeleteIcon(app, icon)}
                                />
                              ))}
                            </div>
                          )}

                          <div className="accordion-actions">
                            <Button
                              size="sm"
                              variant="secondary"
                              disabled={controlsBusy}
                              title="从文件选择器添加 PNG、ICNS、JPG、WebP、HEIC 或 TIFF，也可以直接拖入"
                              onClick={() => void addIcon(app)}
                            >
                              {busyAppId === app.id && busyAction === "add" ? (
                                <span className="spinner" aria-hidden="true" />
                              ) : (
                                <PlusIcon width={14} height={14} />
                              )}
                              {busyAppId === app.id && busyAction === "add" ? "正在添加…" : "添加图标"}
                            </Button>
                            <Button size="sm" variant="ghost" disabled={controlsBusy} onClick={() => onEdit(app.id)}>
                              <PencilIcon width={14} height={14} />
                              编辑
                            </Button>
                            <span className="flex-1" />
                            {!app.isSelf && !finderApp ? (
                              <Button
                                size="sm"
                                variant="danger"
                                disabled={controlsBusy}
                                onClick={() => onDelete(app)}
                                title="删除这条管理记录及其保存的图标素材"
                              >
                                <TrashIcon width={14} height={14} />
                                删除记录
                              </Button>
                            ) : null}
                          </div>

                          <p className="accordion-note">
                            {app.isSelf
                              ? devSelfMode
                                ? "开发模式下可先增删、选中并保存本应用图标；打包后的 .app 才支持实际替换与恢复。悬浮球阴阳球外观保持不变。"
                                : "对本应用点击「应用」将替换当前 .app 图标并同步更新系统程序坞图标，不影响悬浮球阴阳球。"
                              : systemProtected
                                ? finderApp
                                  ? "访达受 macOS 系统保护，选中的图标会直接在自有程序坞与圆环中生效，不会修改系统图标。右键程序坞里的访达可快速「新建访达窗口」。"
                                  : "该应用受 macOS 系统保护，选中的图标会直接在自有程序坞与圆环中生效，不会修改系统图标。"
                                : app.lastAppliedIconId
                                  ? "行首图标来自上次成功记录；它不代表系统中当前正在显示的图标。"
                                  : "行首图标由系统读取；选中的图标仅在点击应用后设置。"}
                          </p>
                        </div>
                      </div>
                    </div>
                  </article>
                );
              })}
            </div>
          )}
        </section>

      </div>

      <DropOverlay visible={dragging} title={dropTitle} detail={dropDetail} />

      <ConfirmDialog
        open={confirm !== null}
        title={
          confirm?.kind === "restore"
            ? "恢复默认图标？"
            : confirm?.kind === "delete-icon"
              ? "删除图标？"
              : "确认批量应用名单"
        }
        description={
          confirm?.kind === "restore" ? (
            <>
              将清除「{confirm.app.name}」由本工具设置的自定义图标，已保存的图标会保留在图标库中。该操作不能恢复你以前手动设置的另一个图标。
            </>
          ) : confirm?.kind === "delete-icon" ? (
            <>
              图标「{confirm.icon.name}」当前为{confirm.app.lastAppliedIconId === confirm.icon.id ? "上次应用的图标" : "选中图标"}。删除后不可恢复，但不会改动系统中已生效的图标。
            </>
          ) : confirm?.kind === "batch" ? (
            <BatchConfirmChecklist
              apps={orderedApps.filter((app) => app.selectedIconId !== null && !isSystemProtectedApp(app))}
              updatedAppIds={updatedAppIds}
              selectedIds={confirm.selectedIds}
              onChange={(nextIds) => setConfirm({ kind: "batch", selectedIds: nextIds })}
            />
          ) : null
        }
        confirmLabel={
          confirm?.kind === "restore"
            ? "恢复默认"
            : confirm?.kind === "delete-icon"
              ? "确认删除"
              : `开始应用（${confirm?.kind === "batch" ? confirm.selectedIds.length : 0}）`
        }
        confirmDisabled={confirm?.kind === "batch" && confirm.selectedIds.length === 0}
        tone={confirm?.kind === "restore" || confirm?.kind === "delete-icon" ? "danger" : "default"}
        onConfirm={runConfirmed}
        onCancel={() => setConfirm(null)}
      />

      <IconPreviewModal
        open={previewModal !== null}
        appId={previewModal?.appId}
        iconId={previewModal?.iconId ?? null}
        iconName={previewModal?.iconName ?? ""}
        onNormalized={async (createdName) => {
          await onChanged();
          setIconRevision((revision) => revision + 1);
          setFeedback({ tone: "success", message: `已生成规范副本「${createdName}」。` });
        }}
        onClose={() => setPreviewModal(null)}
      />
    </main>
  );
}

function RowIcon({ app, revision }: { app: AppEntry; revision: number }) {
  const iconId = isSystemProtectedApp(app) ? app.selectedIconId : app.lastAppliedIconId;
  const [preview, setPreview] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    const request = iconId
      ? managedIconFaithfulPreview(iconId).then((result) => result.previewDataUrl)
      : managedAppSystemIcon(app.id, true);
    void request
      .then((dataUrl) => {
        if (!cancelled) {
          setPreview(dataUrl);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setPreview(null);
        }
      })
      .finally(() => {
        if (!cancelled) {
          setLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [app.id, app.appPath, iconId, revision]);

  if (loading) {
    return <span className="skeleton h-12 w-12 shrink-0 rounded-xl" aria-hidden="true" />;
  }

  if (!preview) {
    return (
      <span className="app-icon-fallback" aria-hidden="true">
        {app.name.slice(0, 1).toUpperCase()}
      </span>
    );
  }

  return <img src={preview} alt="" className="app-icon" />;
}

function AppStatus({ app }: { app: AppEntry }) {
  if (!app.isSelf && isSystemProtectedApp(app)) {
    if (app.selectedIconId) {
      return (
        <span
          className="status-pill status-applied"
          title="受 macOS 系统保护，选中的自定义图标已自动在 Icon Manager 自有程序坞中生效。"
        >
          <span className="status-dot" aria-hidden="true" />
          自有程序坞已生效
        </span>
      );
    }
    return (
      <span className="status-pill status-idle" title="当前在自有程序坞中使用系统默认图标。">
        <span className="status-dot" aria-hidden="true" />
        使用系统默认图标
      </span>
    );
  }
  if (app.selectedIconId && app.lastAppliedIconId && app.selectedIconId !== app.lastAppliedIconId) {
    return (
      <span
        className="status-pill status-pending"
        title="当前选中的图标与上一次应用的图标不同，点击「应用」后才会修改系统图标。"
      >
        <span className="status-dot" aria-hidden="true" />
        已选中新图标 · 未应用
      </span>
    );
  }
  if (app.lastAppliedIconId) {
    return (
      <span
        className="status-pill status-applied"
        title="这是上一次成功应用的记录，不代表系统当前一定仍在使用它。"
      >
        <span className="status-dot" aria-hidden="true" />
        上次应用{app.lastAppliedAt ? ` · ${formatAppliedAt(app.lastAppliedAt)}` : ""}
      </span>
    );
  }
  if (app.selectedIconId) {
    return (
      <span className="status-pill status-selected" title="已选中一张图标，但还没有应用到系统。">
        <span className="status-dot" aria-hidden="true" />
        已选中 · 未应用
      </span>
    );
  }
  return (
    <span className="status-pill status-idle">
      <span className="status-dot" aria-hidden="true" />
      未选择图标
    </span>
  );
}

function IconChoice({
  appId,
  icon,
  selected,
  applied,
  dockOnly,
  disabled,
  active,
  onSelect,
  onPreview,
  onApply,
  onRename,
  onDelete,
}: {
  appId: string;
  icon: IconEntry;
  selected: boolean;
  applied: boolean;
  dockOnly: boolean;
  disabled: boolean;
  active: boolean;
  onSelect: () => void;
  onPreview: () => void;
  onApply: () => void;
  onRename: (nextName: string) => void;
  onDelete: () => void;
}) {
  const [preview, setPreview] = useState<string | null>(null);
  const [contentRatio, setContentRatio] = useState<number | null>(null);
  const [loading, setLoading] = useState(true);
  const [renaming, setRenaming] = useState(false);
  const [draftName, setDraftName] = useState(icon.name);

  useEffect(() => {
    setDraftName(icon.name);
  }, [icon.name]);

  useEffect(() => {
    // Collapsed rows stay mounted for the expand/collapse animation.
    // Only fetching previews for the expanded row avoids loading every icon at once.
    if (!active) {
      return;
    }
    let cancelled = false;
    setLoading(true);
    void managedIconFaithfulPreview(icon.id)
      .then((result) => {
        if (!cancelled) {
          setPreview(result.previewDataUrl);
          setContentRatio(result.contentRatio);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setPreview(null);
          setContentRatio(null);
        }
      })
      .finally(() => {
        if (!cancelled) {
          setLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [icon.id, active]);

  function commitRename() {
    if (!renaming) return;
    setRenaming(false);
    const trimmed = draftName.trim();
    if (trimmed && trimmed !== icon.name) {
      onRename(trimmed);
    } else {
      setDraftName(icon.name);
    }
  }

  const stateSummary = dockOnly
    ? selected
      ? "自有程序坞已生效"
      : "点击切换为程序坞图标"
    : selected && applied
      ? "已选中且为上次应用"
      : selected
        ? "已选中"
        : applied
          ? "上次应用"
          : "点击选中";
  const assessment = paddingAssessment(contentRatio);
  const sizeWarn = assessment && assessment.kind !== "normal" ? assessment : null;

  return (
    <div
      className={`icon-card ${selected ? "is-selected" : ""}`}
      title={`${icon.name} · ${stateSummary}`}
      onKeyDown={(event) => {
        if (event.key === " " && !event.repeat && event.target instanceof HTMLInputElement && event.target.type === "radio") {
          event.preventDefault();
          onPreview();
        }
      }}
    >
      <div className="icon-card-toolbar">
        <button
          type="button"
          className="icon-card-action"
          title="查看大图预览（或聚焦卡片后按空格）"
          aria-label={`放大预览 ${icon.name}`}
          disabled={disabled}
          onClick={onPreview}
        >
          <ZoomInIcon width={12} height={12} />
        </button>
        {!dockOnly ? (
          <button
            type="button"
            className="icon-card-action"
            title="应用此图标（会立即修改系统图标）"
            aria-label={`应用图标 ${icon.name}`}
            disabled={disabled}
            onClick={onApply}
          >
            <CheckCircleIcon width={12} height={12} />
          </button>
        ) : null}
        <button
          type="button"
          className="icon-card-action"
          title="重命名图标"
          aria-label={`重命名图标 ${icon.name}`}
          disabled={disabled}
          onClick={() => {
            setDraftName(icon.name);
            setRenaming(true);
          }}
        >
          <PencilIcon width={12} height={12} />
        </button>
        <button
          type="button"
          className="icon-card-action is-danger"
          title="删除这张图标"
          aria-label={`删除图标 ${icon.name}`}
          disabled={disabled}
          onClick={onDelete}
        >
          <TrashIcon width={12} height={12} />
        </button>
      </div>
      <label className="icon-card-select">
        <input
          type="radio"
          className="sr-only"
          name={`icons-${appId}`}
          aria-label={`${icon.name}（${stateSummary}，按空格可查看大图）`}
          checked={selected}
          disabled={disabled}
          onChange={onSelect}
        />
        <span className="icon-thumb-wrap">
          {loading ? (
            <span className="skeleton icon-thumb" aria-hidden="true" />
          ) : preview ? (
            <img src={preview} alt="" className="icon-thumb" />
          ) : (
            <span className="icon-thumb icon-thumb-empty" aria-hidden="true">
              <ImageIcon width={20} height={20} />
            </span>
          )}
          {applied ? (
            <span className="icon-applied-badge" aria-hidden="true">
              上次应用
            </span>
          ) : null}
          {sizeWarn ? (
            <span className={`icon-size-badge is-${sizeWarn.kind}`} title={sizeWarn.detail}>
              {sizeWarn.label}
            </span>
          ) : null}
          {selected ? (
            <span className="icon-check" aria-hidden="true">
              <CheckIcon width={11} height={11} />
            </span>
          ) : null}
        </span>
        {!renaming ? <span className="icon-name">{icon.name}</span> : null}
      </label>
      {renaming ? (
        <input
          type="text"
          className="icon-rename-input"
          value={draftName}
          maxLength={40}
          aria-label="新的图标名称"
          autoFocus
          onChange={(event) => setDraftName(event.currentTarget.value)}
          onBlur={commitRename}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.preventDefault();
              commitRename();
            } else if (event.key === "Escape") {
              event.preventDefault();
              event.stopPropagation();
              setDraftName(icon.name);
              setRenaming(false);
            }
          }}
        />
      ) : null}
    </div>
  );
}

function BatchResultCard({
  result,
  onDismiss,
}: {
  result: BatchApplyResult;
  onDismiss: () => void;
}) {
  const issues = result.items.filter((item) => item.status !== "success");

  return (
    <div className="result-card" role="status">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <p className="text-sm font-semibold">批量应用完成</p>
          <p className="mt-1 text-xs text-muted">程序坞里已经固定的图标需要手动移除后再固定。</p>
        </div>
        <div className="flex gap-1">
          <Button size="icon-sm" variant="ghost" aria-label="关闭批量结果" title="关闭" onClick={onDismiss}>
            <span aria-hidden="true">×</span>
          </Button>
        </div>
      </div>
      <div className="result-stats">
        <ResultStat label="总计" value={result.total} />
        <ResultStat label="成功" value={result.succeeded} tone="success" />
        <ResultStat label="失败" value={result.failed} tone={result.failed > 0 ? "error" : undefined} />
        <ResultStat label="跳过" value={result.skipped} tone={result.skipped > 0 ? "muted" : undefined} />
      </div>
      {issues.length > 0 ? (
        <ul className="result-issues">
          {issues.map((item) => (
            <li key={item.appId}>
              <span className="font-medium">{item.appName}</span>
              <span className="text-muted">：{item.message}</span>
            </li>
          ))}
        </ul>
      ) : (
        <p className="text-xs text-success">所有应用都已成功应用。</p>
      )}
    </div>
  );
}

function ResultStat({
  label,
  value,
  tone,
}: {
  label: string;
  value: number;
  tone?: "success" | "error" | "muted";
}) {
  return (
    <div className={`result-stat ${tone ? `result-stat-${tone}` : ""}`}>
      <span className="result-stat-value">{value}</span>
      <span className="result-stat-label">{label}</span>
    </div>
  );
}

function BatchConfirmChecklist({
  apps,
  updatedAppIds,
  selectedIds,
  onChange,
}: {
  apps: AppEntry[];
  updatedAppIds: Set<string>;
  selectedIds: string[];
  onChange: (nextIds: string[]) => void;
}) {
  const selectedSet = new Set(selectedIds);
  const updatedGroup = apps.filter((app) => updatedAppIds.has(app.id));
  const otherGroup = apps.filter((app) => !updatedAppIds.has(app.id));

  function toggleOne(appId: string, checked: boolean) {
    if (checked) {
      onChange([...selectedIds, appId]);
    } else {
      onChange(selectedIds.filter((id) => id !== appId));
    }
  }

  function renderRow(app: AppEntry) {
    const selectedIcon = app.icons.find((icon) => icon.id === app.selectedIconId);
    return (
      <label key={app.id} className="batch-check-item">
        <input
          type="checkbox"
          checked={selectedSet.has(app.id)}
          onChange={(event) => toggleOne(app.id, event.currentTarget.checked)}
        />
        <span className="batch-check-name">{app.name}</span>
        {selectedIcon ? <span className="batch-check-icon">→ {selectedIcon.name}</span> : null}
      </label>
    );
  }

  return (
    <div className="batch-checklist-wrap">
      <div className="batch-checklist-head">
        <span>将仅修改以下勾选应用的系统图标（程序坞固定项需手动重新固定）：</span>
        <span className="batch-checklist-actions">
          <button
            type="button"
            className="batch-link-btn"
            onClick={() => onChange(apps.map((app) => app.id))}
          >
            全选
          </button>
          <button
            type="button"
            className="batch-link-btn"
            onClick={() => onChange([])}
          >
            全不选
          </button>
        </span>
      </div>
      <div className="batch-checklist-scroll">
        {updatedGroup.length > 0 ? (
          <div className="batch-check-group">
            <p className="batch-check-group-label">可能已更新的应用</p>
            {updatedGroup.map(renderRow)}
          </div>
        ) : null}
        {otherGroup.length > 0 ? (
          <div className="batch-check-group">
            {updatedGroup.length > 0 ? <p className="batch-check-group-label">其他应用</p> : null}
            {otherGroup.map(renderRow)}
          </div>
        ) : null}
      </div>
    </div>
  );
}

function formatAppliedAt(value: string): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) {
    return "已记录";
  }
  return date.toLocaleString("zh-CN", {
    month: "numeric",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}
