import { listen } from "@tauri-apps/api/event";
import { useEffect, useImperativeHandle, useState, type Ref } from "react";
import {
  addManagedIcon,
  applyAllManagedIcons,
  applyManagedIcon,
  catalogError,
  describeManagedApp,
  iconNameFromFile,
  managedAppSystemIcon,
  managedIconPreview,
  pickManagedIcon,
  restoreManagedIcon,
  selectManagedIcon,
  type AppMetadata,
  type BatchApplyResult,
  type BatchProgress,
} from "../catalog";
import { Button } from "../components/Button";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { DropOverlay } from "../components/DropOverlay";
import { FeedbackBanner, type Feedback } from "../components/FeedbackBanner";
import {
  CheckIcon,
  ChevronDownIcon,
  ImageIcon,
  LayersIcon,
  PencilIcon,
  PlusIcon,
  TrashIcon,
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

type ConfirmState = { kind: "restore"; app: AppEntry } | { kind: "batch" };

type BusyAction = "apply" | "restore" | "add";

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

  const controlsBusy = busyAppId !== null || batching;
  const orderedApps = [
    ...apps.filter((app) => app.isSelf),
    ...apps.filter((app) => !app.isSelf),
  ];
  const expandedApp = orderedApps.find((app) => app.id === expandedId) ?? null;

  const { dragging, kinds } = useFileDrop(
    (paths) => void handleDrop(paths),
    !controlsBusy && confirm === null,
  );
  useImperativeHandle(activityRef, () => controlsBusy || dragging || confirm !== null);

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
        tone: "info",
        message: `已选中「${icon.name}」。点击「应用」后才会修改系统图标。`,
      });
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

  async function applyAll() {
    if (batching || busyAppId !== null) {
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
      const result = await applyAllManagedIcons();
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
      setFeedback({ tone: "success", message: `已添加图标「${selected.name}」。` });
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
        setFeedback({ tone: "info", message: "只支持拖入 .app 应用包、PNG 或 ICNS 图标。" });
      }
      return;
    }
    if (!expandedApp) {
      setFeedback({
        tone: "info",
        message: "请先展开一个应用，再把 PNG 或 ICNS 拖进窗口，图标会加入该应用的图标库。",
      });
      return;
    }
    await addDroppedIcons(expandedApp, pngPaths);
  }

  function runConfirmed() {
    const current = confirm;
    setConfirm(null);
    if (!current) {
      return;
    }
    if (current.kind === "restore") {
      void restoreDefault(current.app);
    } else {
      void applyAll();
    }
  }

  const dropTitle =
    kinds.apps > 0
      ? "松开以新增应用"
      : `松开以添加 ${kinds.pngs} 张图标`;
  const dropDetail =
    kinds.apps > 0
      ? "将打开新增页面并自动填入这个 .app；PNG 和 ICNS 可以在编辑页继续拖入。"
      : expandedApp
        ? `图标会加入「${expandedApp.name}」的图标库。`
        : "请先展开一个应用，PNG 或 ICNS 才能加入图标库。";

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
              disabled={controlsBusy || apps.length === 0}
              title="对所有已选中图标的应用逐个执行替换"
              onClick={() => setConfirm({ kind: "batch" })}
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
                选择一个 .app。有对应内置图标时会自动加入；也可以再拖入 PNG 或 ICNS。
              </p>
              <Button variant="primary" onClick={onCreate}>
                <PlusIcon width={15} height={15} />
                新增第一个应用
              </Button>
            </div>
          ) : (
            <div className="space-y-3">
              {orderedApps.map((app) => {
                const expanded = expandedId === app.id;
                const devSelfMode = app.isSelf && !app.appPath;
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
                          </span>
                          <span className="app-subline">
                            <AppStatus app={app} />
                            <span className="app-state-text">
                              {devSelfMode
                                ? "开发模式：打包后将自动指向 Icon Manager.app"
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
                          variant="secondary"
                          disabled={controlsBusy || !app.selectedIconId}
                          title={app.selectedIconId ? "把选中的图标应用到系统" : "请先展开并选中一张图标"}
                          onClick={() => void applySelected(app)}
                        >
                          {busyAppId === app.id && busyAction === "apply" ? "正在应用…" : "应用"}
                        </Button>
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
                            <p className="hint-text">点击缩略图只会选中，不会修改系统。</p>
                          </div>

                          {app.icons.length === 0 ? (
                            <div className="icon-empty">
                              <ImageIcon width={20} height={20} />
                              <p>这个应用还没有图标。</p>
                              <p className="hint-text">拖入 PNG 或 ICNS，或点击下方的「添加图标」。</p>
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
                                  disabled={controlsBusy}
                                  active={expanded}
                                  onSelect={() => void chooseIcon(app, icon)}
                                />
                              ))}
                            </div>
                          )}

                          <div className="accordion-actions">
                            <Button
                              size="sm"
                              variant="secondary"
                              disabled={controlsBusy}
                              title="从文件选择器添加 PNG 或 ICNS，也可以直接拖入"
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
                            {!app.isSelf ? (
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
        title={confirm?.kind === "restore" ? "恢复默认图标？" : "全部应用？"}
        description={
          confirm?.kind === "restore" ? (
            <>
              将清除「{confirm.app.name}」由本工具设置的自定义图标，已保存的图标会保留在图标库中。该操作不能恢复你以前手动设置的另一个图标。
            </>
          ) : (
            <>将对所有已选中图标的应用逐个执行替换。某个应用失败不会中断其他应用。程序坞里已经固定的图标不会因此更新。</>
          )
        }
        confirmLabel={confirm?.kind === "restore" ? "恢复默认" : "开始应用"}
        tone={confirm?.kind === "restore" ? "danger" : "default"}
        onConfirm={runConfirmed}
        onCancel={() => setConfirm(null)}
      />
    </main>
  );
}

function RowIcon({ app, revision }: { app: AppEntry; revision: number }) {
  const iconId = app.lastAppliedIconId;
  const [preview, setPreview] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    const request = iconId
      ? managedIconPreview(iconId).then((result) => result.previewDataUrl)
      : managedAppSystemIcon(app.id);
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
  disabled,
  active,
  onSelect,
}: {
  appId: string;
  icon: IconEntry;
  selected: boolean;
  disabled: boolean;
  active: boolean;
  onSelect: () => void;
}) {
  const [preview, setPreview] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    // Collapsed rows stay mounted for the expand/collapse animation.
    // Only fetching previews for the expanded row avoids loading every icon at once.
    if (!active) {
      return;
    }
    let cancelled = false;
    setLoading(true);
    void managedIconPreview(icon.id)
      .then((result) => {
        if (!cancelled) {
          setPreview(result.previewDataUrl);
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
  }, [icon.id, active]);

  return (
    <label className={`icon-card ${selected ? "is-selected" : ""}`} title={`${icon.name} · 点击选中`}>
      <input
        type="radio"
        className="sr-only"
        name={`icons-${appId}`}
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
        {selected ? (
          <span className="icon-check" aria-hidden="true">
            <CheckIcon width={11} height={11} />
          </span>
        ) : null}
      </span>
      <span className="icon-name">{icon.name}</span>
    </label>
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
