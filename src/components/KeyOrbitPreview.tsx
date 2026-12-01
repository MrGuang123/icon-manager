import { invoke } from "@tauri-apps/api/core";
import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { catalogError } from "../catalog";

const DISPLAY_KEYS = new Map([
  ["Meta", "⌘"], ["Shift", "⇧"], ["Alt", "⌥"], ["Control", "⌃"],
  [" ", "␣"], ["Enter", "⏎"], ["Backspace", "⌫"],
]);

let sessionChange = Promise.resolve();

function setEnabled(enabled: boolean) {
  const next = sessionChange.then(() => invoke<void>("set_key_orbit_enabled", { enabled }));
  // Serialize a tab's cleanup with toggles from its replacement.
  sessionChange = next.catch(() => {});
  return next;
}

export function KeyOrbitPreview() {
  const id = useId();
  const [enabled, setPreviewEnabled] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const mounted = useRef(false);
  const requested = useRef(false);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      if (requested.current) {
        requested.current = false;
        void setEnabled(false).catch(() => {});
      }
    };
  }, []);

  useEffect(() => {
    if (enabled) input.current?.focus();
  }, [enabled]);

  async function toggle() {
    const next = !enabled;
    requested.current = next;
    setBusy(true);
    setError(null);
    try {
      await setEnabled(next);
      if (mounted.current) setPreviewEnabled(next);
    } catch (reason) {
      if (mounted.current) {
        requested.current = enabled;
        setError(catalogError(reason).message);
      }
    } finally {
      if (mounted.current) setBusy(false);
    }
  }

  function previewKey(event: KeyboardEvent<HTMLInputElement>) {
    if (!enabled || busy || event.nativeEvent.isComposing) return;
    const glyph = DISPLAY_KEYS.get(event.key) ?? (/^[!-~]$/.test(event.key) ? event.key : null);
    if (glyph === null) return;
    void invoke("push_key_orbit_glyph", { glyph }).catch((reason) => {
      if (mounted.current && requested.current) setError(catalogError(reason).message);
    });
  }

  return (
    <section className="dev-card" aria-label="按键环绕预览">
      <div className="dev-focus-head">
        <strong className="dev-section-title">按键环绕</strong>
        <button type="button" className="dev-chip-btn" aria-pressed={enabled} disabled={busy}
          onClick={() => void toggle()}>
          {enabled ? "关闭预览" : "开启预览"}
        </button>
      </div>
      {enabled && (
        <label className="dev-muted dev-key-orbit-input" htmlFor={id}>
          在预览区按键，字符会出现在悬浮球周围。
          <input id={id} ref={input} className="dev-input" type="text" value="" readOnly
            autoComplete="off" placeholder="按下字母、数字或符号" onKeyDown={previewKey} />
        </label>
      )}
      {error && <p className="dev-error-inline" role="alert">{error}</p>}
    </section>
  );
}
