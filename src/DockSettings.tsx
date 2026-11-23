import { invoke } from "@tauri-apps/api/core";
import { useEffect, useId, useImperativeHandle, useRef, useState, type CSSProperties, type Ref } from "react";
import { IconSettings, type IconSettingsHandle } from "./App";
import { catalogError } from "./catalog";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { FeedbackBanner } from "./components/FeedbackBanner";
import { XIcon } from "./components/Icons";
import type { AppEntry, DockDisplayMode } from "./types/models";

type Tab = "icons" | "general";
type Destination = Tab | "close";

export type DockSettingsHandle = { requestClose: () => void };

type DockSettingsProps = {
  ref?: Ref<DockSettingsHandle>;
  style: CSSProperties;
  apps: AppEntry[];
  loading: boolean;
  loadError: string | null;
  reload: () => Promise<void>;
  mode: DockDisplayMode;
  onModeChanged: (mode: DockDisplayMode) => void;
  onClose: () => void;
};

export function DockSettings({ ref, style, apps, loading, loadError, reload, mode, onModeChanged, onClose }: DockSettingsProps) {
  const id = useId();
  const [tab, setTab] = useState<Tab>("icons");
  const [pending, setPending] = useState<Destination | null>(null);
  const [savingDraft, setSavingDraft] = useState(false);
  const [savingMode, setSavingMode] = useState(false);
  const [modeError, setModeError] = useState<string | null>(null);
  const management = useRef<IconSettingsHandle>(null);
  const iconsTab = useRef<HTMLButtonElement>(null);
  const generalTab = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    (tab === "icons" ? iconsTab : generalTab).current?.focus();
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
    if (destination === tab || pending || savingMode || management.current?.canLeave() === false) return;
    if (management.current?.draft()?.dirty) setPending(destination);
    else go(destination);
  }

  useImperativeHandle(ref, () => ({ requestClose: () => request("close") }));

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
            request(tab === "icons" ? "general" : "icons");
          }
        }}>
          <button ref={iconsTab} type="button" role="tab" id={id + "-icons"} aria-selected={tab === "icons"}
            aria-controls={id + "-content"} tabIndex={tab === "icons" ? 0 : -1} onClick={() => request("icons")}>
            图标设置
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
