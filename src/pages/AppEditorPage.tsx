import { useEffect, useImperativeHandle, useRef, useState, type Ref } from "react";
import {
  catalogError,
  createManagedApp,
  describeManagedApp,
  iconNameFromFile,
  inspectManagedIcon,
  isFinderApp,
  isSystemProtectedApp,
  listBuiltinIcons,
  managedIconFaithfulPreview,
  pickManagedApp,
  pickManagedIcons,
  updateManagedApp,
  type AppMetadata,
  type BuiltinIconPreview,
  type IconDraft,
  type ManagedIcon,
} from "../catalog";
import { Button } from "../components/Button";
import { DropOverlay } from "../components/DropOverlay";
import { FeedbackBanner, type Feedback } from "../components/FeedbackBanner";
import { IconPreviewModal } from "../components/IconPreviewModal";
import {
  CheckCircleIcon,
  ChevronLeftIcon,
  FolderIcon,
  ImageIcon,
  InfoIcon,
  PlusIcon,
  TrashIcon,
  ZoomInIcon,
} from "../components/Icons";
import { fileNameFromPath, isAppPath, isIconPath, useFileDrop } from "../hooks/useFileDrop";
import type { AppEntry, EditorMode } from "../types/models";

type DraftIcon = {
  key: string;
  existingId?: string;
  sourcePath?: string;
  name: string;
  previewDataUrl: string | null;
  lowResolution?: boolean;
};

export type AppEditorHandle = {
  dirty: boolean;
  busy: boolean;
  save: () => Promise<boolean>;
};

type AppEditorPageProps = {
  ref?: Ref<AppEditorHandle>;
  mode: EditorMode;
  app: AppEntry | null;
  draftApp: AppMetadata | null;
  onCancel: () => void;
  onSaved: () => void;
};

type BusyState = "app" | "icons" | "save" | null;

let draftSequence = 0;

function newDraftKey(): string {
  draftSequence += 1;
  return `draft-${Date.now()}-${draftSequence}`;
}

export function AppEditorPage({ ref, mode, app, draftApp, onCancel, onSaved }: AppEditorPageProps) {
  const title = mode === "create" ? "新增应用" : "编辑应用";
  const initialPath = app?.appPath ?? draftApp?.path ?? "";
  const initialName = app?.name ?? draftApp?.name ?? "";
  const initialBundleId = app?.bundleId ?? draftApp?.bundleId ?? null;

  const [appPath, setAppPath] = useState(initialPath);
  const [appName, setAppName] = useState(initialName);
  const [bundleId, setBundleId] = useState<string | null>(initialBundleId);
  const [icons, setIcons] = useState<DraftIcon[]>([]);
  const [bundledIcons, setBundledIcons] = useState<BuiltinIconPreview[]>([]);
  const [loadingBundled, setLoadingBundled] = useState(false);
  const [loadingIcons, setLoadingIcons] = useState(Boolean(app));
  const [feedback, setFeedback] = useState<Feedback | null>(null);
  const [previewIcon, setPreviewIcon] = useState<{ id: string; name: string } | null>(null);
  const feedbackRegion = useRef<HTMLDivElement>(null);
  const [busy, setBusy] = useState<BusyState>(null);

  const isSelf = mode === "edit" && Boolean(app?.isSelf);
  const isFinder = mode === "edit" && Boolean(app && !app.isSelf && isFinderApp(app));
  const targetLocked = isSelf || isFinder;
  const isSystemProtected = !isSelf && isSystemProtectedApp({ path: appPath, bundleId });
  const isBusy = busy !== null || loadingIcons;
  const displayedIconCount = (loadingIcons && app ? app.icons.length : icons.length) + (mode === "create" ? bundledIcons.length : 0);
  const canSave = (targetLocked || Boolean(appPath)) && (mode === "create" || isFinder || icons.length > 0);
  const dirty = mode === "create"
    ? Boolean(appPath || icons.length)
    : appPath !== initialPath || (!loadingIcons && (
      icons.length !== app?.icons.length || icons.some((icon, index) => {
        const saved = app?.icons[index];
        return icon.existingId !== saved?.id || icon.name !== saved?.name;
      })
    ));

  useEffect(() => {
    if (!app) {
      setIcons([]);
      setLoadingIcons(false);
      return;
    }
    let cancelled = false;
    setLoadingIcons(true);
    void (async () => {
      const results = await Promise.allSettled(
        app.icons.map(async (icon) => ({
          icon,
          preview: await managedIconFaithfulPreview(icon.id),
        })),
      );
      if (cancelled) {
        return;
      }
      let failed = 0;
      const loaded: DraftIcon[] = results.map((result, index) => {
        const icon = app.icons[index];
        const preview = result.status === "fulfilled" ? result.value.preview.previewDataUrl : null;
        if (!preview) {
          failed += 1;
        }
        return {
          key: icon.id,
          existingId: icon.id,
          name: icon.name,
          previewDataUrl: preview,
        };
      });
      setIcons(loaded);
      setLoadingIcons(false);
      if (failed > 0) {
        setFeedback({
          tone: "error",
          message: `有 ${failed} 张已保存图标的预览无法读取，可能是素材文件丢失。你仍可以保留或删除这条记录。`,
        });
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [app]);

  useEffect(() => {
    if (mode !== "create" || !bundleId) {
      setBundledIcons([]);
      setLoadingBundled(false);
      return;
    }
    let cancelled = false;
    setLoadingBundled(true);
    void listBuiltinIcons(bundleId)
      .then((icons) => {
        if (!cancelled) {
          setBundledIcons(icons);
        }
      })
      .catch((error) => {
        if (!cancelled) {
          setBundledIcons([]);
          setFeedback({ tone: "error", message: catalogError(error).message });
        }
      })
      .finally(() => {
        if (!cancelled) {
          setLoadingBundled(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [bundleId, mode]);

  function applyMetadata(metadata: AppMetadata) {
    setAppPath(metadata.path);
    setAppName(metadata.name);
    setBundleId(metadata.bundleId);
  }

  function appendPngs(items: ManagedIcon[]) {
    if (items.length === 0) {
      return;
    }
    setIcons((current) => [
      ...current,
      ...items.map((item) => ({
        key: newDraftKey(),
        sourcePath: item.path,
        name: item.name,
        previewDataUrl: item.previewDataUrl,
        lowResolution: item.lowResolution,
      })),
    ]);
  }

  async function chooseApp() {
    setBusy("app");
    setFeedback(null);
    try {
      const selected = await pickManagedApp();
      if (selected) {
        applyMetadata(selected);
      }
    } catch (error) {
      setFeedback({ tone: "error", message: catalogError(error).message });
    } finally {
      setBusy(null);
    }
  }

  async function addPngs() {
    setBusy("icons");
    setFeedback(null);
    try {
      const selected = await pickManagedIcons();
      if (selected.length > 0) {
        appendPngs(selected);
        const lowResCount = selected.filter((item) => item.lowResolution).length;
        setFeedback({
          tone: lowResCount > 0 ? "info" : "success",
          message: lowResCount > 0
            ? `已加入 ${selected.length} 张图标（其中 ${lowResCount} 张低于 512px，在 Finder 大图标下可能发糊），保存后才会写入图标库。`
            : `已加入 ${selected.length} 张图标，保存后才会写入图标库。`,
        });
      }
    } catch (error) {
      setFeedback({ tone: "error", message: catalogError(error).message });
    } finally {
      setBusy(null);
    }
  }

  async function applyDroppedApp(path: string) {
    setBusy("app");
    setFeedback(null);
    try {
      const metadata = await describeManagedApp(path);
      applyMetadata(metadata);
      setFeedback({ tone: "success", message: `已填入「${metadata.name}」。` });
    } catch (error) {
      setFeedback({ tone: "error", message: catalogError(error).message });
    } finally {
      setBusy(null);
    }
  }

  async function addDroppedPngs(paths: string[]) {
    setBusy("icons");
    setFeedback(null);
    const added: ManagedIcon[] = [];
    const failures: string[] = [];
    try {
      for (const path of paths) {
        const name = iconNameFromFile(fileNameFromPath(path));
        try {
          added.push(await inspectManagedIcon(path));
        } catch (error) {
          failures.push(`${name}：${catalogError(error).message}`);
        }
      }
      appendPngs(added);
      if (failures.length > 0) {
        setFeedback({
          tone: "error",
          message: `已加入 ${added.length} 张，${failures.length} 张无法导入。${failures.join("；")}`,
        });
      } else if (added.length > 0) {
        const lowResCount = added.filter((item) => item.lowResolution).length;
        setFeedback({
          tone: lowResCount > 0 ? "info" : "success",
          message: lowResCount > 0
            ? `已加入 ${added.length} 张图标（其中 ${lowResCount} 张低于 512px，在 Finder 大图标下可能发糊），保存后才会写入图标库。`
            : `已加入 ${added.length} 张图标，保存后才会写入图标库。`,
        });
      }
    } finally {
      setBusy(null);
    }
  }

  async function handleDrop(paths: string[]) {
    const appPaths = paths.filter(isAppPath);
    const pngPaths = paths.filter(isIconPath);
    if (appPaths.length === 0 && pngPaths.length === 0) {
      setFeedback({ tone: "info", message: "只支持拖入 .app 应用包，或 PNG / ICNS / JPG / WebP / HEIC / TIFF 图标。" });
      return;
    }
    if (appPaths.length > 0) {
      if (targetLocked) {
        setFeedback({
          tone: "info",
          message: isSelf
            ? "本应用记录已锁定目标应用，不支持替换为其他 .app。"
            : "内置访达记录已锁定目标应用，不支持替换为其他 .app。",
        });
      } else {
        await applyDroppedApp(appPaths[0]);
      }
    }
    if (pngPaths.length > 0) {
      await addDroppedPngs(pngPaths);
    }
  }

  const { dragging, kinds } = useFileDrop((paths) => void handleDrop(paths), !isBusy);
  useImperativeHandle(ref, () => ({ dirty, busy: busy !== null || dragging, save }));
  const dropTitle =
    !targetLocked && kinds.apps > 0 && kinds.pngs > 0
      ? "松开以填入应用和图标"
      : !targetLocked && kinds.apps > 0
        ? "松开以填入应用"
        : kinds.pngs > 0
          ? `松开以添加 ${kinds.pngs} 张图标`
          : "当前编辑页已锁定目标应用";
  const dropDetail =
    !targetLocked && kinds.apps > 0
      ? "会自动读取应用名称和 Bundle Identifier。"
      : kinds.pngs > 0
        ? "图标会先加入草稿，点击保存后才写入本地图标库。"
        : isSelf
          ? "本应用记录不支持改绑为其他 .app，请拖入 PNG、ICNS、JPG、WebP、HEIC 或 TIFF 图标。"
          : "内置访达记录不支持改绑为其他 .app，请拖入 PNG、ICNS、JPG、WebP、HEIC 或 TIFF 图标。";

  function removeIcon(icon: DraftIcon) {
    setIcons((current) => current.filter((item) => item.key !== icon.key));
    if (app && icon.existingId && app.selectedIconId === icon.existingId) {
      setFeedback({
        tone: "info",
        message: "你删除了当前选中的图标。保存后会从剩余图标中自动选中第一张。",
      });
    }
  }

  function updateName(key: string, name: string) {
    setIcons((current) => current.map((item) => (item.key === key ? { ...item, name } : item)));
  }

  function saveError(message: string): false {
    setFeedback({ tone: "error", message });
    window.requestAnimationFrame(() => feedbackRegion.current?.scrollIntoView({ block: "nearest" }));
    return false;
  }

  async function save(): Promise<boolean> {
    if (isBusy) return false;
    if (!targetLocked && !appPath) {
      return saveError("请先选择一个应用程序。");
    }
    if (mode === "edit" && !app) {
      return saveError("找不到要编辑的应用，请返回列表后重试。");
    }
    if (mode === "edit" && !isFinder && icons.length === 0) {
      return saveError("请至少保留一张图标。");
    }
    setBusy("save");
    setFeedback(null);
    const drafts: IconDraft[] = icons.map((icon) => ({
      existingId: icon.existingId,
      sourcePath: icon.sourcePath,
      name: icon.name,
    }));
    try {
      if (mode === "create") {
        await createManagedApp(appPath, drafts);
      } else if (app) {
        await updateManagedApp(app.id, appPath, drafts);
      }
      onSaved();
      return true;
    } catch (error) {
      return saveError(catalogError(error).message);
    } finally {
      setBusy(null);
    }
  }

  return (
    <main className="stage">
      <div className="page">
        <header className="page-header editor-header">
          <div className="min-w-0">
            <button type="button" className="back-link" onClick={onCancel} disabled={isBusy}>
              <ChevronLeftIcon width={15} height={15} />
              返回应用库
            </button>
            <h1 className="page-title mt-3">{title}</h1>
            <p className="hint-text mt-2">保存只写入本地配置，不会修改系统图标。</p>
          </div>
          <div className="editor-summary" aria-hidden="true">
            <span className="summary-number">{displayedIconCount}</span>
            <span className="summary-label">张图标</span>
          </div>
        </header>

        <section className="panel editor-panel" aria-label={title} aria-busy={isBusy}>
          <div className="form-card">
            <div className="section-head">
              <div>
                <h2 className="section-title">目标应用</h2>
                <p className="section-desc">
                  {isSelf
                    ? "本应用目标已自动锁定，不支持更改为其他应用。"
                    : isFinder
                      ? "内置访达目标已锁定，不支持更改为其他应用。"
                      : "选择或拖入一个 macOS 应用包（.app）。"}
                </p>
              </div>
              {targetLocked ? (
                <span className="self-badge self-badge-lock">
                  {isSelf ? "本应用 · 已锁定" : "内置访达 · 已锁定"}
                </span>
              ) : (
                <Button
                  variant="secondary"
                  size="sm"
                  disabled={isBusy}
                  onClick={() => void chooseApp()}
                  title="打开文件选择器"
                >
                  {busy === "app" ? <span className="spinner" aria-hidden="true" /> : <FolderIcon width={14} height={14} />}
                  {busy === "app" ? "正在读取…" : appPath ? "重新选择" : "选择应用"}
                </Button>
              )}
            </div>

            <div className={`app-target ${targetLocked || appPath ? "is-set" : ""}`}>
              <span className="app-target-icon" aria-hidden="true">
                <FolderIcon width={22} height={22} />
              </span>
              <div className="min-w-0 flex-1">
                <p className="app-target-name">{appName || "尚未选择应用"}</p>
                <p className="path-line" title={appPath || undefined}>
                  {isSelf && !appPath
                    ? "开发模式：打包后将自动指向 Icon Manager.app"
                    : appPath || "从 Finder 拖入 .app，或点击右上角选择应用。"}
                </p>
                <p className="bundle-line">{bundleId ?? "无 Bundle Identifier"}</p>
              </div>
              <span className="drop-hint">{isSelf ? "自动定位" : isFinder ? "系统内置" : "拖入 .app"}</span>
            </div>
            {isSystemProtected ? (
              <p className="hint-text mt-3">
                该应用受 macOS 系统保护，无法修改系统图标；保存并选中图标后，会直接在 Icon Manager 自有程序坞与圆环中生效
                {isFinderApp({ path: appPath, bundleId }) ? "，右键程序坞里的访达还可「新建访达窗口」" : ""}。
              </p>
            ) : null}
          </div>

          <div className="form-card">
            <div className="section-head">
              <div>
                <h2 className="section-title">
                  图标
                  <span className="count-badge count-badge-sm ml-2">{displayedIconCount}</span>
                </h2>
                <p className="section-desc">支持 PNG、ICNS、JPG、WebP、HEIC 和 TIFF。可一次选择多张，也可以直接拖入窗口。</p>
              </div>
              <Button
                variant="primary"
                size="sm"
                disabled={isBusy}
                onClick={() => void addPngs()}
                title="可多选 PNG、ICNS、JPG、WebP、HEIC 或 TIFF；也可以把它们拖进窗口"
              >
                {busy === "icons" ? <span className="spinner" aria-hidden="true" /> : <PlusIcon width={14} height={14} />}
                {busy === "icons" ? "正在导入…" : "添加图标"}
              </Button>
            </div>

            {mode === "create" && bundledIcons.length > 0 ? (
              <div className="mb-4">
                <p className="section-desc mb-3">保存时会把这些内置图标加入这个应用。保存后仍可以删除不需要的。</p>
                <div className="editor-icon-grid">
                  {bundledIcons.map((icon) => (
                    <article key={`${icon.format}-${icon.name}`} className="editor-icon-card">
                      <div className="editor-thumb-wrap">
                        <img src={icon.previewDataUrl} alt="" className="editor-thumb" />
                      </div>
                      <p className="icon-name">{icon.name}</p>
                      <p className="editor-icon-meta">{icon.format === "icns" ? "内置 ICNS" : "内置 PNG"}</p>
                    </article>
                  ))}
                </div>
              </div>
            ) : null}

            {loadingIcons ? (
              <div className="editor-icon-grid" aria-hidden="true">
                {[0, 1, 2].map((item) => (
                  <div key={item} className="editor-icon-card">
                    <span className="skeleton h-24 w-24 rounded-xl" />
                    <span className="skeleton mt-3 h-8 w-full rounded-lg" />
                  </div>
                ))}
              </div>
            ) : icons.length === 0 && bundledIcons.length === 0 ? (
              <div className="upload-empty">
                <span className="upload-icon">
                  <ImageIcon width={24} height={24} />
                </span>
                <p className="text-sm font-semibold">{loadingBundled ? "正在查找内置图标…" : "还没有图标"}</p>
                <p className="hint-text">
                  {loadingBundled
                    ? "有对应素材时会在保存时自动加入。"
                    : mode === "create"
                      ? "可以先保存应用，之后在列表里添加图标。也可以现在拖入 PNG、ICNS、JPG、WebP、HEIC 或 TIFF。"
                      : isFinder
                        ? "拖入 PNG、ICNS、JPG、WebP、HEIC 或 TIFF，或点击「添加图标」。访达不保留自定义图标时会使用系统默认图标。"
                        : "拖入 PNG、ICNS、JPG、WebP、HEIC 或 TIFF，或点击「添加图标」。编辑时至少保留一张图标。"}
                </p>
                <Button variant="secondary" size="sm" disabled={isBusy} onClick={() => void addPngs()}>
                  <PlusIcon width={14} height={14} />
                  选择图标
                </Button>
              </div>
            ) : (
              <div className="editor-icon-grid">
                {icons.map((icon) => (
                  <EditorIconCard
                    key={icon.key}
                    icon={icon}
                    disabled={isBusy}
                    onChangeName={(name) => updateName(icon.key, name)}
                    onPreview={icon.existingId ? () => setPreviewIcon({ id: icon.existingId!, name: icon.name }) : undefined}
                    onRemove={() => removeIcon(icon)}
                  />
                ))}
                <button
                  type="button"
                  className="add-tile"
                  disabled={isBusy}
                  onClick={() => void addPngs()}
                  title="继续添加 PNG、ICNS、JPG、WebP、HEIC 或 TIFF"
                >
                  <PlusIcon width={20} height={20} />
                  <span>添加图标</span>
                </button>
              </div>
            )}
          </div>

          <div ref={feedbackRegion}>
            <FeedbackBanner feedback={feedback} onDismiss={() => setFeedback(null)} />
          </div>

          <div className="editor-actions">
            <p className="editor-action-hint">
              <InfoIcon width={14} height={14} />
              <span>
                {isSystemProtected
                  ? "保存后选中图标即可在自有程序坞中生效，不会修改系统图标。"
                  : "保存后回到列表点击「应用」，才会修改系统图标。"}
              </span>
            </p>
            <div className="editor-action-buttons">
              <Button variant="ghost" onClick={onCancel} disabled={isBusy}>
                取消
              </Button>
              <Button
                variant="primary"
                onClick={() => void save()}
                disabled={isBusy || loadingIcons || loadingBundled || !canSave}
                title={
                  canSave
                    ? "保存到本地配置"
                    : mode === "edit"
                      ? "请至少保留一张图标"
                      : "请先选择一个应用程序"
                }
              >
                {busy === "save" ? <span className="spinner" aria-hidden="true" /> : <CheckCircleIcon width={15} height={15} />}
                {busy === "save" ? "正在保存…" : mode === "create" ? "保存应用" : "保存修改"}
              </Button>
            </div>
          </div>
        </section>

        <footer className="page-footer">
          <span>图标素材会复制到本工具的数据目录，原文件之后被删除也不影响这里。</span>
        </footer>
      </div>

      <DropOverlay visible={dragging} title={dropTitle} detail={dropDetail} />

      <IconPreviewModal
        open={previewIcon !== null}
        iconId={previewIcon?.id ?? null}
        iconName={previewIcon?.name ?? ""}
        onClose={() => setPreviewIcon(null)}
      />
    </main>
  );
}

function EditorIconCard({
  icon,
  disabled,
  onChangeName,
  onPreview,
  onRemove,
}: {
  icon: DraftIcon;
  disabled: boolean;
  onChangeName: (name: string) => void;
  onPreview?: () => void;
  onRemove: () => void;
}) {
  return (
    <article className="editor-icon-card">
      <div className="editor-thumb-wrap">
        {icon.previewDataUrl ? (
          <img src={icon.previewDataUrl} alt="" className="editor-thumb" />
        ) : (
          <span className="editor-thumb editor-thumb-missing">
            <ImageIcon width={22} height={22} />
            <span>预览不可用</span>
          </span>
        )}
        {onPreview ? (
          <Button
            size="icon-sm"
            variant="secondary"
            className="icon-zoom"
            aria-label={`放大预览 ${icon.name}`}
            title="查看大图预览"
            disabled={disabled}
            onClick={onPreview}
          >
            <ZoomInIcon width={13} height={13} />
          </Button>
        ) : null}
        <Button
          size="icon-sm"
          variant="danger"
          className="icon-delete"
          aria-label={`删除图标 ${icon.name}`}
          title="从草稿中删除这张图标"
          disabled={disabled}
          onClick={onRemove}
        >
          <TrashIcon width={13} height={13} />
        </Button>
      </div>
      <label className="block">
        <span className="sr-only">图标名称</span>
        <input
          className="text-input"
          value={icon.name}
          maxLength={40}
          placeholder="图标名称"
          disabled={disabled}
          onChange={(event) => onChangeName(event.currentTarget.value)}
        />
      </label>
      <p className="editor-icon-meta">
        {icon.lowResolution
          ? "在 Finder 大图标下可能发糊"
          : icon.existingId
            ? "已保存"
            : "待保存"}
      </p>
    </article>
  );
}
