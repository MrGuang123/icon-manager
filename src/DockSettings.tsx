import { invoke } from "@tauri-apps/api/core";
import { relaunch } from "@tauri-apps/plugin-process";
import { useEffect, useId, useImperativeHandle, useRef, useState, type CSSProperties, type Ref } from "react";
import { DeveloperTools } from "./DeveloperTools";
import { IconSettings, type IconSettingsHandle } from "./IconSettings";
import { catalogError, pickManagedApp } from "./catalog";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { FeedbackBanner } from "./components/FeedbackBanner";
import { XIcon } from "./components/Icons";
import { useAppUpdater } from "./hooks/useAppUpdater";
import type { FocusTimerController } from "./hooks/useFocusTimer";
import { KEY_ORBIT_THEMES } from "./key-orbit-themes";
import type {
  AppEntry,
  DockDisplayMode,
  DockRingStyle,
  KeyOrbitDuration,
  KeyOrbitFilterMode,
  KeyOrbitFontSize,
  KeyOrbitStatus,
  KeyOrbitTheme,
} from "./types/models";
import { formatByteProgress } from "./utils/updaterState";

export type SettingsTab = "icons" | "tools" | "general";
type Destination = SettingsTab | "close";

const TAB_ORDER: SettingsTab[] = ["icons", "tools", "general"];

export type DockSettingsHandle = {
  requestClose: () => void;
  selectTab: (tab: SettingsTab) => void;
};

type KeyOrbitPreferencesPatch = {
  filterMode?: KeyOrbitFilterMode;
  excludedBundleIds?: string[];
  fontSize?: KeyOrbitFontSize;
  duration?: KeyOrbitDuration;
  combineShortcuts?: boolean;
  combineRepeats?: boolean;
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
  keyOrbitStatus: KeyOrbitStatus;
  keyOrbitNotice: string | null;
  onClearKeyOrbitNotice: () => void;
  onRefreshKeyOrbitStatus: () => Promise<KeyOrbitStatus | null>;
  onKeyOrbitStatusChanged: (status: KeyOrbitStatus) => void;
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
  keyOrbitStatus,
  keyOrbitNotice,
  onClearKeyOrbitNotice,
  onRefreshKeyOrbitStatus,
  onKeyOrbitStatusChanged,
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
  const [savingKeyOrbit, setSavingKeyOrbit] = useState(false);
  const [savingKeyOrbitTheme, setSavingKeyOrbitTheme] = useState(false);
  const [checkingKeyOrbitPermission, setCheckingKeyOrbitPermission] = useState(false);
  const [restartingForPermission, setRestartingForPermission] = useState(false);
  const [keyOrbitError, setKeyOrbitError] = useState<string | null>(null);
  const {
    enabled: keyOrbitEnabled,
    permissionGranted: keyOrbitPermissionGranted,
    theme: keyOrbitTheme,
    filterMode: keyOrbitFilterMode,
    excludedBundleIds: keyOrbitExcludedBundleIds,
    fontSize: keyOrbitFontSize,
    duration: keyOrbitDuration,
    combineShortcuts: keyOrbitCombineShortcuts,
    combineRepeats: keyOrbitCombineRepeats,
  } = keyOrbitStatus;
  const [savingKeyOrbitPrefs, setSavingKeyOrbitPrefs] = useState(false);
  const updater = useAppUpdater();
  const management = useRef<IconSettingsHandle>(null);
  const iconsTab = useRef<HTMLButtonElement>(null);
  const toolsTab = useRef<HTMLButtonElement>(null);
  const generalTab = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    const target = tab === "icons" ? iconsTab : tab === "tools" ? toolsTab : generalTab;
    target.current?.focus();
  }, [tab]);

  useEffect(() => {
    if (tab === "general") {
      void onRefreshKeyOrbitStatus();
    }
  }, [tab, onRefreshKeyOrbitStatus]);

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
      || savingKeyOrbit
      || savingKeyOrbitTheme
      || savingKeyOrbitPrefs
      || restartingForPermission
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

  async function changeKeyOrbitEnabled(next: boolean) {
    if (next === keyOrbitEnabled || savingKeyOrbit) return;
    setSavingKeyOrbit(true);
    setKeyOrbitError(null);
    onClearKeyOrbitNotice();
    try {
      const status = await invoke<KeyOrbitStatus>("set_key_orbit_enabled", {
        enabled: next,
      });
      onKeyOrbitStatusChanged(status);
    } catch (error) {
      await onRefreshKeyOrbitStatus();
      setKeyOrbitError(catalogError(error).message);
    } finally {
      setSavingKeyOrbit(false);
    }
  }

  async function changeKeyOrbitTheme(next: KeyOrbitTheme) {
    if (next === keyOrbitTheme || savingKeyOrbitTheme) return;
    setSavingKeyOrbitTheme(true);
    setKeyOrbitError(null);
    onClearKeyOrbitNotice();
    try {
      const status = await invoke<KeyOrbitStatus>("set_key_orbit_theme", {
        theme: next,
      });
      onKeyOrbitStatusChanged(status);
    } catch (error) {
      setKeyOrbitError(catalogError(error).message);
    } finally {
      setSavingKeyOrbitTheme(false);
    }
  }

  async function updateKeyOrbitPreferences(patch: KeyOrbitPreferencesPatch) {
    if (savingKeyOrbitPrefs) return;
    setSavingKeyOrbitPrefs(true);
    setKeyOrbitError(null);
    onClearKeyOrbitNotice();
    try {
      const status = await invoke<KeyOrbitStatus>("update_key_orbit_preferences", {
        preferences: patch,
      });
      onKeyOrbitStatusChanged(status);
    } catch (error) {
      setKeyOrbitError(catalogError(error).message);
    } finally {
      setSavingKeyOrbitPrefs(false);
    }
  }

  async function addExcludedApp() {
    if (savingKeyOrbitPrefs) return;
    setKeyOrbitError(null);
    onClearKeyOrbitNotice();
    try {
      const selected = await pickManagedApp();
      if (!selected) return;
      if (!selected.bundleId) {
        setKeyOrbitError(`「${selected.name}」没有 Bundle Identifier，无法加入排除名单。`);
        return;
      }
      if (keyOrbitExcludedBundleIds.includes(selected.bundleId)) {
        return;
      }
      await updateKeyOrbitPreferences({
        excludedBundleIds: [...keyOrbitExcludedBundleIds, selected.bundleId],
      });
    } catch (error) {
      setKeyOrbitError(catalogError(error).message);
    }
  }

  async function removeExcludedApp(bundleId: string) {
    await updateKeyOrbitPreferences({
      excludedBundleIds: keyOrbitExcludedBundleIds.filter((item) => item !== bundleId),
    });
  }

  async function openInputMonitoringSettings() {
    setKeyOrbitError(null);
    onClearKeyOrbitNotice();
    try {
      await invoke("open_input_monitoring_settings");
    } catch (error) {
      setKeyOrbitError(catalogError(error).message);
    }
  }

  async function recheckKeyOrbitPermission() {
    if (checkingKeyOrbitPermission) return;
    setCheckingKeyOrbitPermission(true);
    setKeyOrbitError(null);
    onClearKeyOrbitNotice();
    try {
      const status = await onRefreshKeyOrbitStatus();
      if (status && !status.permissionGranted) {
        setKeyOrbitError(
          "当前进程仍读取到未授权。如果您刚才在「输入监控」中刚开启或删旧重加了条目，macOS 需要重启本应用才会生效，请点击「重启应用」。",
        );
      }
    } finally {
      setCheckingKeyOrbitPermission(false);
    }
  }

  async function restartForPermission() {
    if (restartingForPermission) return;
    setRestartingForPermission(true);
    setKeyOrbitError(null);
    try {
      await relaunch();
    } catch (error) {
      setRestartingForPermission(false);
      setKeyOrbitError(`未能自动重启应用，请右键悬浮球退出后手动重新打开：${catalogError(error).message}`);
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
          <DeveloperTools focus={focus} />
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

            <fieldset className="dock-mode-field" disabled={savingKeyOrbit || restartingForPermission}>
              <legend>显示按键</legend>
              <label className="dock-mode-option dock-mode-toggle">
                <input
                  type="checkbox"
                  role="switch"
                  checked={keyOrbitEnabled}
                  onChange={(event) => void changeKeyOrbitEnabled(event.target.checked)}
                />
                <span>
                  <strong>在悬浮球周围实时显示键盘按键</strong>
                  <span>
                    仅使用 macOS「输入监控」只读权限（不申请辅助功能），密码框自动静默并显示锁形提示（不记录输入内容）；切换系统输入源时显示当前中/英/日/韩标识（注：拼音输入法内用 Shift 切换中英文属于输入法内部状态，不触发系统输入源变更；中文打字时显示原始按键而非候选词）。仅在悬浮球收起时显示，横条程序坞模式下不显示；悬浮球圆环展开时按键会自动收起圆环。
                  </span>
                </span>
              </label>

              {mode !== "ball" && keyOrbitEnabled && (
                <p className="dock-key-orbit-mode-note">
                  当前为横条模式，切换到悬浮球后显示按键。
                </p>
              )}

              <div className="dock-key-orbit-section-label">按键配色预设</div>
              <div
                className="dock-key-orbit-themes"
                role="radiogroup"
                aria-label="按键配色预设"
              >
                {KEY_ORBIT_THEMES.map((preset) => {
                  const selected = preset.id === keyOrbitTheme;
                  return (
                    <button
                      key={preset.id}
                      type="button"
                      role="radio"
                      aria-checked={selected}
                      disabled={savingKeyOrbitTheme}
                      className={selected ? "dock-key-orbit-theme-card is-selected" : "dock-key-orbit-theme-card"}
                      style={{
                        "--theme-accent": preset.preview.accentColor,
                        "--theme-glow": preset.preview.glowColor,
                        "--theme-mod": preset.preview.modColor,
                        "--theme-ring": preset.preview.ringColor,
                      } as CSSProperties}
                      onClick={() => void changeKeyOrbitTheme(preset.id)}
                    >
                      <span className="dock-key-orbit-swatch" aria-hidden="true">
                        <span
                          className="dock-key-orbit-swatch-text"
                          style={{ backgroundImage: preset.preview.textGradient }}
                        >
                          Aa
                        </span>
                        <span className="dock-key-orbit-swatch-mod">⌘</span>
                      </span>
                      <span className="dock-key-orbit-theme-meta">
                        <strong>{preset.name}</strong>
                        <span>{preset.subtitle}</span>
                      </span>
                    </button>
                  );
                })}
              </div>

              <div className="dock-key-orbit-section-label">显示范围</div>
              <div className="dock-key-orbit-segmented" role="radiogroup" aria-label="按键显示范围">
                {([
                  ["all", "全部按键"],
                  ["shortcutsAndFunction", "仅快捷键与功能键"],
                ] as const).map(([value, label]) => (
                  <button
                    key={value}
                    type="button"
                    role="radio"
                    aria-checked={keyOrbitFilterMode === value}
                    disabled={savingKeyOrbitPrefs}
                    className={keyOrbitFilterMode === value ? "is-active" : ""}
                    onClick={() => void updateKeyOrbitPreferences({ filterMode: value })}
                  >
                    {label}
                  </button>
                ))}
              </div>

              <div className="dock-key-orbit-row-grid">
                <div>
                  <div className="dock-key-orbit-section-label">字号与轨道</div>
                  <div className="dock-key-orbit-segmented" role="radiogroup" aria-label="按键字号">
                    {([
                      ["small", "小"],
                      ["medium", "中"],
                      ["large", "大"],
                    ] as const).map(([value, label]) => (
                      <button
                        key={value}
                        type="button"
                        role="radio"
                        aria-checked={keyOrbitFontSize === value}
                        disabled={savingKeyOrbitPrefs}
                        className={keyOrbitFontSize === value ? "is-active" : ""}
                        onClick={() => void updateKeyOrbitPreferences({ fontSize: value })}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                </div>
                <div>
                  <div className="dock-key-orbit-section-label">停留时长</div>
                  <div className="dock-key-orbit-segmented" role="radiogroup" aria-label="按键停留时长">
                    {([
                      ["short", "1.5 秒"],
                      ["medium", "2 秒"],
                      ["long", "3 秒"],
                    ] as const).map(([value, label]) => (
                      <button
                        key={value}
                        type="button"
                        role="radio"
                        aria-checked={keyOrbitDuration === value}
                        disabled={savingKeyOrbitPrefs}
                        className={keyOrbitDuration === value ? "is-active" : ""}
                        onClick={() => void updateKeyOrbitPreferences({ duration: value })}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                </div>
              </div>

              <div className="dock-key-orbit-exclude-head">
                <div className="dock-key-orbit-section-label">合并显示（可选，默认关闭）</div>
              </div>
              <label className="dock-mode-option dock-mode-toggle">
                <input
                  type="checkbox"
                  role="switch"
                  checked={keyOrbitCombineShortcuts}
                  disabled={savingKeyOrbitPrefs}
                  onChange={(event) =>
                    void updateKeyOrbitPreferences({ combineShortcuts: event.target.checked })
                  }
                />
                <span>
                  <strong>快捷键合并为整体（如 ⌘C）</strong>
                  <span>开启后，修饰键与主键按 ⌃⌥⇧⌘ 顺序合并为单颗胶囊展示；单独轻点修饰键时仍单独显示。</span>
                </span>
              </label>
              <label className="dock-mode-option dock-mode-toggle">
                <input
                  type="checkbox"
                  role="switch"
                  checked={keyOrbitCombineRepeats}
                  disabled={savingKeyOrbitPrefs}
                  onChange={(event) =>
                    void updateKeyOrbitPreferences({ combineRepeats: event.target.checked })
                  }
                />
                <span>
                  <strong>连按同键合并计数（如 ×3）</strong>
                  <span>开启后，600ms 内连续按下同一按键时直接递增 ×N 徽标并延长停留，不再重复排满轨道。</span>
                </span>
              </label>

              <div className="dock-key-orbit-exclude-head">
                <div className="dock-key-orbit-section-label">排除应用（在这些应用前景打字时不显示）</div>
                <button
                  type="button"
                  className="dock-updater-btn"
                  disabled={savingKeyOrbitPrefs}
                  onClick={() => void addExcludedApp()}
                >
                  添加排除应用
                </button>
              </div>
              {keyOrbitExcludedBundleIds.length > 0 ? (
                <div className="dock-key-orbit-excluded-list">
                  {keyOrbitExcludedBundleIds.map((bundleId) => {
                    const matchedApp = apps.find((item) => item.bundleId === bundleId);
                    return (
                      <span key={bundleId} className="dock-key-orbit-excluded-chip">
                        <span>{matchedApp ? `${matchedApp.name} (${bundleId})` : bundleId}</span>
                        <button
                          type="button"
                          aria-label={`移除排除应用 ${bundleId}`}
                          disabled={savingKeyOrbitPrefs}
                          onClick={() => void removeExcludedApp(bundleId)}
                        >
                          ×
                        </button>
                      </span>
                    );
                  })}
                </div>
              ) : (
                <p className="dock-field-hint">尚未添加排除应用。密码框会自动静默，无需手动排除。</p>
              )}

              <div className="dock-key-orbit-meta">
                <span
                  className={
                    keyOrbitPermissionGranted
                      ? "dock-key-orbit-status is-granted"
                      : "dock-key-orbit-status is-missing"
                  }
                >
                  输入监控权限：
                  {keyOrbitPermissionGranted ? "已授权" : "未授权（需重启新版本生效）"}
                  {mode !== "ball" ? " · 切换到悬浮球模式后显示" : ""}
                </span>
                <div className="dock-key-orbit-actions">
                  <button
                    type="button"
                    className="dock-updater-btn"
                    onClick={() => void openInputMonitoringSettings()}
                  >
                    打开输入监控设置
                  </button>
                  <button
                    type="button"
                    className="dock-updater-btn"
                    disabled={checkingKeyOrbitPermission}
                    onClick={() => void recheckKeyOrbitPermission()}
                  >
                    {checkingKeyOrbitPermission ? "检测中..." : "重新检测"}
                  </button>
                  {!keyOrbitPermissionGranted && (
                    <button
                      type="button"
                      className="dock-updater-btn dock-updater-btn-primary"
                      disabled={restartingForPermission}
                      onClick={() => void restartForPermission()}
                    >
                      {restartingForPermission ? "正在重启..." : "重启应用"}
                    </button>
                  )}
                </div>
              </div>

              {!keyOrbitPermissionGranted && (
                <div className="dock-key-orbit-guide">
                  <p>
                    如果系统「输入监控」里的开关明明已是开启状态但仍显示未授权，通常是因为<strong>应用重新打包或覆盖升级后签名发生变化</strong>，旧开关实际仍指向旧版本：
                  </p>
                  <ol>
                    <li>点击「打开输入监控设置」，选中 <code>Icon Manager</code> 后点左下角 <strong>「-」移除旧记录</strong>；</li>
                    <li>点左下角 <strong>「+」重新添加</strong>当前新版本的 <code>Icon Manager.app</code> 并开启开关；</li>
                    <li>点击上方 <strong>「重启应用」</strong>，即可恢复实时按键显示。</li>
                  </ol>
                </div>
              )}
            </fieldset>
            {(keyOrbitError || keyOrbitNotice) && (
              <FeedbackBanner feedback={{ tone: "error", message: keyOrbitError ?? keyOrbitNotice ?? "" }} />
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
