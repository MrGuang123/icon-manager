import { invoke } from "@tauri-apps/api/core";
import { useEffect, useId, useImperativeHandle, useRef, useState, type CSSProperties, type Ref } from "react";
import { DeveloperTools } from "./DeveloperTools";
import { IconSettings, type IconSettingsHandle } from "./IconSettings";
import { catalogError } from "./catalog";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { FeedbackBanner } from "./components/FeedbackBanner";
import { XIcon } from "./components/Icons";
import { useAppUpdater } from "./hooks/useAppUpdater";
import type { FocusTimerController } from "./hooks/useFocusTimer";
import type { AppEntry, DockDisplayMode, DockRingStyle } from "./types/models";
import { formatByteProgress } from "./utils/updaterState";

export type SettingsTab = "icons" | "tools" | "general";
type Destination = SettingsTab | "close";

const TAB_ORDER: SettingsTab[] = ["icons", "tools", "general"];

export type DockSettingsHandle = {
  requestClose: () => void;
  selectTab: (tab: SettingsTab) => void;
};

type DockSettingsProps = {
  ref?: Ref<DockSettingsHandle>;
  style: CSSProperties;
  apps: AppEntry[];
  loading: boolean;
  loadError: string | null;
  reload: () => Promise<void>;
  initialTab?: SettingsTab;
  focus: FocusTimerController;
  keyOrbitAvailable: boolean;
  mode: DockDisplayMode;
  onModeChanged: (mode: DockDisplayMode) => void;
  ringStyle: DockRingStyle;
  onRingStyleChanged: (style: DockRingStyle) => void;
  fullscreenOverlay: boolean;
  onFullscreenOverlayChanged: (enabled: boolean) => void;
  onClose: () => void;
};

const RING_STYLE_OPTIONS: { value: DockRingStyle; label: string; description: string }[] = [
  {
    value: "astrolabe",
    label: "浑天星盘",
    description: "深空星海叠刻度双星轨、巡星光点与星核日冕，含星系旋展与悬停星线",
  },
  {
    value: "starfield",
    label: "深空星海",
    description: "深邃玄蓝星云、多层呼吸星尘、指针轻视差与偶发流星，含星系旋展与悬停星线",
  },
  {
    value: "classic",
    label: "经典墨盘",
    description: "简洁半透明黑金墨盘与静态轨道，180ms 极简缩放展开",
  },
];

export function DockSettings({
  ref,
  style,
  apps,
  loading,
  loadError,
  reload,
  initialTab = "icons",
  focus,
  keyOrbitAvailable,
  mode,
  onModeChanged,
  ringStyle,
  onRingStyleChanged,
  fullscreenOverlay,
  onFullscreenOverlayChanged,
  onClose,
}: DockSettingsProps) {
  const id = useId();
  const [tab, setTab] = useState<SettingsTab>(initialTab);
  const [pending, setPending] = useState<Destination | null>(null);
  const [savingDraft, setSavingDraft] = useState(false);
  const [savingMode, setSavingMode] = useState(false);
  const [modeError, setModeError] = useState<string | null>(null);
  const [savingRingStyle, setSavingRingStyle] = useState(false);
  const [ringStyleError, setRingStyleError] = useState<string | null>(null);
  const [savingFullscreenOverlay, setSavingFullscreenOverlay] = useState(false);
  const [fullscreenOverlayError, setFullscreenOverlayError] = useState<string | null>(null);
  const updater = useAppUpdater();
  const management = useRef<IconSettingsHandle>(null);
  const iconsTab = useRef<HTMLButtonElement>(null);
  const toolsTab = useRef<HTMLButtonElement>(null);
  const generalTab = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    const target = tab === "icons" ? iconsTab : tab === "tools" ? toolsTab : generalTab;
    target.current?.focus();
  }, [tab]);

  function go(destination: Destination) {
    setPending(null);
    if (destination === "close") {
      onClose();
    } else {
      setTab(destination);
    }
  }

  function request(destination: Destination) {
    if (
      destination === tab
      || pending
      || savingMode
      || savingRingStyle
      || savingFullscreenOverlay
      || updater.phase === "downloading"
      || management.current?.canLeave() === false
    ) {
      return;
    }
    if (management.current?.draft()?.dirty) setPending(destination);
    else go(destination);
  }

  useImperativeHandle(ref, () => ({
    requestClose: () => request("close"),
    selectTab: (next: SettingsTab) => request(next),
  }));

  async function saveAndContinue() {
    const editor = management.current?.draft();
    if (!editor || !pending || savingDraft) return;
    setSavingDraft(true);
    try {
      if (await editor.save()) go(pending);
      else setPending(null); // Show the editor's error with the draft still mounted.
    } finally {
      setSavingDraft(false);
    }
  }

  async function changeMode(next: DockDisplayMode) {
    if (next === mode || savingMode) return;
    setSavingMode(true);
    setModeError(null);
    try {
      await invoke("set_dock_display_mode", { mode: next });
      onModeChanged(next);
    } catch (error) {
      setModeError(catalogError(error).message);
    } finally {
      setSavingMode(false);
    }
  }

  async function changeRingStyle(next: DockRingStyle) {
    if (next === ringStyle || savingRingStyle) return;
    setSavingRingStyle(true);
    setRingStyleError(null);
    try {
      await invoke("set_dock_ring_style", { style: next });
      onRingStyleChanged(next);
    } catch (error) {
      setRingStyleError(catalogError(error).message);
    } finally {
      setSavingRingStyle(false);
    }
  }

  async function changeFullscreenOverlay(next: boolean) {
    if (next === fullscreenOverlay || savingFullscreenOverlay) return;
    setSavingFullscreenOverlay(true);
    setFullscreenOverlayError(null);
    try {
      await invoke("set_fullscreen_overlay", { enabled: next });
      onFullscreenOverlayChanged(next);
    } catch (error) {
      setFullscreenOverlayError(catalogError(error).message);
    } finally {
      setSavingFullscreenOverlay(false);
    }
  }

  return (
    <section className="dock-settings-panel" style={style} id="dock-settings-panel" aria-label="设置"
      onKeyDown={(event) => {
        if (event.key === "Escape" && !event.defaultPrevented && !pending) {
          event.stopPropagation();
          request("close");
        }
      }}>
      <header className="dock-settings-header">
        <div className="dock-settings-tabs" role="tablist" aria-label="设置分类" onKeyDown={(event) => {
          if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
            event.preventDefault();
            const index = TAB_ORDER.indexOf(tab);
            const delta = event.key === "ArrowRight" ? 1 : -1;
            const next = TAB_ORDER[(index + delta + TAB_ORDER.length) % TAB_ORDER.length];
            request(next);
          }
        }}>
          <button ref={iconsTab} type="button" role="tab" id={id + "-icons"} aria-selected={tab === "icons"}
            aria-controls={id + "-content"} tabIndex={tab === "icons" ? 0 : -1} onClick={() => request("icons")}>
            图标设置
          </button>
          <button ref={toolsTab} type="button" role="tab" id={id + "-tools"} aria-selected={tab === "tools"}
            aria-controls={id + "-content"} tabIndex={tab === "tools" ? 0 : -1} onClick={() => request("tools")}>
            效率工具
          </button>
          <button ref={generalTab} type="button" role="tab" id={id + "-general"} aria-selected={tab === "general"}
            aria-controls={id + "-content"} tabIndex={tab === "general" ? 0 : -1} onClick={() => request("general")}>
            通用设置
          </button>
        </div>
        <button className="dock-settings-close" type="button" aria-label="关闭设置" title="关闭设置" onClick={() => request("close")}>
          <XIcon width={17} height={17} />
        </button>
      </header>
      <div key={tab} role="tabpanel" id={id + "-content"} aria-labelledby={id + "-" + tab} className="dock-settings-content">
        {tab === "icons" ? (
          <IconSettings ref={management} apps={apps} loading={loading} loadError={loadError} reload={reload} />
        ) : tab === "tools" ? (
          <DeveloperTools focus={focus} keyOrbitAvailable={keyOrbitAvailable} />
        ) : (
          <div className="dock-general-settings">
            <fieldset className="dock-mode-field" disabled={savingMode}>
              <legend>显示方式</legend>
              <label className="dock-mode-option">
                <input type="radio" name="dock-display-mode" checked={mode === "dock"} onChange={() => void changeMode("dock")} />
                <span><strong>程序坞</strong><span>始终显示应用图标</span></span>
              </label>
              <label className="dock-mode-option">
                <input type="radio" name="dock-display-mode" checked={mode === "ball"} onChange={() => void changeMode("ball")} />
                <span><strong>悬浮球</strong><span>单击后在原处展开</span></span>
              </label>
            </fieldset>
            {modeError && <FeedbackBanner feedback={{ tone: "error", message: modeError }} />}

            <fieldset className="dock-mode-field" disabled={savingRingStyle}>
              <legend>圆环风格</legend>
              <p className="dock-field-hint">作用于悬浮球展开后的圆环视图；横条程序坞与阴阳球保持不变。</p>
              {RING_STYLE_OPTIONS.map((option) => (
                <label key={option.value} className="dock-mode-option">
                  <input
                    type="radio"
                    name="dock-ring-style"
                    checked={ringStyle === option.value}
                    onChange={() => void changeRingStyle(option.value)}
                  />
                  <span><strong>{option.label}</strong><span>{option.description}</span></span>
                </label>
              ))}
            </fieldset>
            {ringStyleError && <FeedbackBanner feedback={{ tone: "error", message: ringStyleError }} />}

            <fieldset className="dock-mode-field" disabled={savingFullscreenOverlay}>
              <legend>全屏空间可见</legend>
              <label className="dock-mode-option dock-mode-toggle">
                <input
                  type="checkbox"
                  role="switch"
                  checked={fullscreenOverlay}
                  onChange={(event) => void changeFullscreenOverlay(event.target.checked)}
                />
                <span>
                  <strong>在原生全屏应用上方保持可见</strong>
                  <span>
                    开启后，悬浮球与程序坞可在全屏应用空间内叠加显示，运行期间不在系统程序坞和 Cmd+Tab 中显示；关闭后恢复系统程序坞与 Cmd+Tab 图标。两种模式下自身图标管理均保持有效。
                  </span>
                </span>
              </label>
            </fieldset>
            {fullscreenOverlayError && (
              <FeedbackBanner feedback={{ tone: "error", message: fullscreenOverlayError }} />
            )}

            <fieldset className="dock-mode-field dock-updater-field">
              <legend>版本与更新</legend>
              <div className="dock-updater-top">
                <span className="dock-updater-version">
                  当前版本 <strong>v{updater.info.currentVersion}</strong>
                </span>
                <div className="dock-updater-actions">
                  <button
                    type="button"
                    className="dock-updater-btn dock-updater-btn-primary"
                    disabled={updater.phase === "checking" || updater.phase === "downloading"}
                    onClick={() => void updater.checkForUpdates()}
                  >
                    {updater.phase === "checking" ? "正在检查..." : "检查更新"}
                  </button>
                  <button
                    type="button"
                    className="dock-updater-btn"
                    onClick={() => void updater.openReleasesPage()}
                  >
                    前往 GitHub 下载 .dmg
                  </button>
                </div>
              </div>
              <p className="dock-field-hint">
                仅在您主动点击「检查更新」时请求 GitHub Releases，不后台静默联网或上传数据。免费版升级或重装后如遇系统提示，按引导允许或下载 .dmg 覆盖即可完整保留所有配置与图标。
              </p>

              {updater.phase === "upToDate" && (
                <p className="dock-updater-status is-ok">当前已是最新版本。</p>
              )}

              {updater.details && (updater.phase === "available" || updater.phase === "downloading") && (
                <div className="dock-updater-release">
                  <div className="dock-updater-release-head">
                    <strong>发现新版本 v{updater.details.version}</strong>
                    {updater.details.date && <span>{updater.details.date}</span>}
                  </div>
                  {updater.details.notes && (
                    <pre className="dock-updater-notes">{updater.details.notes}</pre>
                  )}
                  {updater.phase === "downloading" && updater.progress ? (
                    <div className="dock-updater-progress">
                      <div className="dock-updater-progress-bar">
                        <span
                          style={{
                            width: updater.progress.percent !== null ? `${updater.progress.percent}%` : "42%",
                          }}
                        />
                      </div>
                      <span className="dock-updater-progress-text">
                        正在下载更新：{formatByteProgress(updater.progress.downloadedBytes, updater.progress.totalBytes)}
                        {updater.progress.percent !== null ? ` (${updater.progress.percent}%)` : ""}
                      </span>
                    </div>
                  ) : (
                    <div className="dock-updater-actions">
                      <button
                        type="button"
                        className="dock-updater-btn dock-updater-btn-primary"
                        onClick={() => void updater.installUpdate()}
                      >
                        下载并安装更新
                      </button>
                      <button
                        type="button"
                        className="dock-updater-btn"
                        onClick={() => void updater.openReleasesPage()}
                      >
                        手动下载 .dmg
                      </button>
                    </div>
                  )}
                </div>
              )}

              {updater.phase === "readyToRestart" && (
                <div className="dock-updater-release">
                  <p className="dock-updater-status is-ok">新版本已下载并完成安装，重启应用后生效。</p>
                  <div className="dock-updater-actions">
                    <button
                      type="button"
                      className="dock-updater-btn dock-updater-btn-primary"
                      onClick={() => void updater.restartToApply()}
                    >
                      立即重启完成更新
                    </button>
                  </div>
                </div>
              )}

              {updater.error && (
                <FeedbackBanner feedback={{ tone: "error", message: updater.error }} />
              )}
            </fieldset>
          </div>
        )}
      </div>
      <ConfirmDialog
        open={pending !== null}
        title="保存图标配置的更改？"
        description="这个应用的配置还有未保存的更改。"
        cancelLabel="继续编辑"
        confirmLabel="保存并继续"
        alternative={{ label: "放弃更改", onChoose: () => { if (pending) go(pending); } }}
        busy={savingDraft}
        onConfirm={() => void saveAndContinue()}
        onCancel={() => setPending(null)}
      />
    </section>
  );
}
