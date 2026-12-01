import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { catalogError, createSnippet, deleteSnippet, listSnippets, updateSnippet } from "./catalog";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { FeedbackBanner, type Feedback } from "./components/FeedbackBanner";
import { PencilIcon, PlusIcon, TrashIcon } from "./components/Icons";
import { KeyOrbitPreview } from "./components/KeyOrbitPreview";
import type { FocusTimerController } from "./hooks/useFocusTimer";
import type { SnippetEntry } from "./types/models";
import {
  convertTimestampOrDate,
  decodeBase64Utf8,
  decodeJwtLocal,
  decodeUrlText,
  encodeBase64Utf8,
  encodeUrlText,
  formatColorOutputs,
  formatJson,
  formatTimestampSnapshot,
  generateUuids,
  parseColor,
  type JwtDecodeResult,
  type TimestampUnit,
} from "./utils/devTools";
import {
  EYE_CARE_REMINDER,
  FOCUS_MAX_MINUTES,
  FOCUS_MIN_MINUTES,
  FOCUS_PRESET_MINUTES,
  parseFocusMinutes,
} from "./utils/focusTimer";

type SubTool = "timestamp" | "codec" | "snippets" | "uuidColor";
type CodecKind = "json" | "base64" | "url" | "jwt";

async function copyText(text: string): Promise<boolean> {
  if (!text) return false;
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Fallback below handles WKWebView non-activating panel clipboard edge cases.
  }
  const textarea = document.createElement("textarea");
  textarea.value = text;
  textarea.setAttribute("readonly", "");
  textarea.style.position = "fixed";
  textarea.style.opacity = "0";
  textarea.style.pointerEvents = "none";
  document.body.appendChild(textarea);
  textarea.select();
  let ok = false;
  try {
    ok = document.execCommand("copy");
  } catch {
    ok = false;
  } finally {
    document.body.removeChild(textarea);
  }
  return ok;
}

function FocusControlBar({ focus }: { focus: FocusTimerController }) {
  const [customMinutes, setCustomMinutes] = useState("15");
  const [inputError, setInputError] = useState<string | null>(null);
  const { state, formattedRemaining } = focus;

  function startCustom() {
    const minutes = parseFocusMinutes(customMinutes);
    if (minutes === null) {
      setInputError(`请输入 ${FOCUS_MIN_MINUTES}～${FOCUS_MAX_MINUTES} 之间的整数分钟。`);
      return;
    }
    setInputError(null);
    focus.start(minutes);
  }

  return (
    <section className="dev-focus-bar" aria-label="专注钟与护眼提醒">
      <div className="dev-focus-head">
        <div>
          <strong className="dev-section-title">阴阳球专注钟 / 护眼提醒</strong>
          <p className="dev-muted">
            {state.status === "idle" && "未计时时零轮询；开启后在阴阳球外缘显示墨绿底环与流动小花火。"}
            {state.status === "running" && `专注进行中 · 剩余 ${formattedRemaining}`}
            {state.status === "paused" && `已暂停 · 剩余 ${formattedRemaining}`}
            {state.status === "completed" && EYE_CARE_REMINDER}
          </p>
        </div>
        {(state.status === "running" || state.status === "paused") && (
          <span className="dev-focus-clock" aria-live="polite">{formattedRemaining}</span>
        )}
      </div>

      <div className="dev-focus-actions">
        <div className="dev-inline-group">
          {FOCUS_PRESET_MINUTES.map((minutes) => (
            <button
              key={minutes}
              type="button"
              className="dev-chip-btn"
              onClick={() => {
                setInputError(null);
                focus.start(minutes);
              }}
            >
              {minutes} 分钟
            </button>
          ))}
          <form
            className="dev-custom-minutes"
            onSubmit={(event) => {
              event.preventDefault();
              startCustom();
            }}
          >
            <input
              type="number"
              min={FOCUS_MIN_MINUTES}
              max={FOCUS_MAX_MINUTES}
              step={1}
              className="dev-input dev-minutes-input"
              aria-label="自定义专注分钟数"
              value={customMinutes}
              onChange={(event) => {
                setCustomMinutes(event.target.value);
                setInputError(null);
              }}
            />
            <button type="submit" className="dev-chip-btn">自定义开始</button>
          </form>
        </div>

        <div className="dev-inline-group">
          {state.status === "running" && (
            <button type="button" className="dev-chip-btn is-accent" onClick={focus.pause}>暂停</button>
          )}
          {state.status === "paused" && (
            <button type="button" className="dev-chip-btn is-accent" onClick={focus.resume}>继续</button>
          )}
          {(state.status === "running" || state.status === "paused") && (
            <button type="button" className="dev-chip-btn" onClick={focus.stop}>结束</button>
          )}
          {state.status === "completed" && (
            <button type="button" className="dev-chip-btn is-accent" onClick={focus.acknowledge}>
              我知道了
            </button>
          )}
        </div>
      </div>
      {inputError && <p className="dev-error-inline" role="alert">{inputError}</p>}
    </section>
  );
}

function TimestampTool({ onCopy }: { onCopy: (label: string, text: string) => void }) {
  const [nowMs, setNowMs] = useState(() => Date.now());
  const [rawInput, setRawInput] = useState(() => String(Math.floor(Date.now() / 1000)));
  const [unit, setUnit] = useState<TimestampUnit>("auto");

  useEffect(() => {
    const timer = window.setInterval(() => {
      setNowMs(Date.now());
    }, 1000);
    return () => window.clearInterval(timer);
  }, []);

  const current = formatTimestampSnapshot(nowMs);
  const converted = useMemo(() => convertTimestampOrDate(rawInput, unit), [rawInput, unit]);

  const rows: { label: string; value: string }[] = converted.ok
    ? [
        { label: "秒级时间戳", value: String(converted.data.seconds) },
        { label: "毫秒级时间戳", value: String(converted.data.milliseconds) },
        { label: "本地时间", value: converted.data.localText },
        { label: "UTC 时间", value: converted.data.utcText },
        { label: "ISO 8601", value: converted.data.isoText },
      ]
    : [];

  return (
    <div className="dev-card">
      <div className="dev-now-row">
        <div className="dev-now-chip">
          <span className="dev-muted">当前秒</span>
          <code>{current.seconds}</code>
          <button type="button" className="dev-copy-btn" onClick={() => onCopy("当前秒级时间戳", String(current.seconds))}>
            复制
          </button>
        </div>
        <div className="dev-now-chip">
          <span className="dev-muted">当前毫秒</span>
          <code>{current.milliseconds}</code>
          <button type="button" className="dev-copy-btn" onClick={() => onCopy("当前毫秒时间戳", String(current.milliseconds))}>
            复制
          </button>
        </div>
        <button
          type="button"
          className="dev-chip-btn"
          onClick={() => setRawInput(String(Math.floor(Date.now() / 1000)))}
        >
          填入此刻
        </button>
      </div>

      <div className="dev-field-row">
        <input
          type="text"
          className="dev-input dev-mono"
          aria-label="时间戳或日期时间输入"
          placeholder="输入秒/毫秒时间戳，或 YYYY-MM-DD HH:mm:ss / ISO 8601"
          value={rawInput}
          onChange={(event) => setRawInput(event.target.value)}
        />
        <select
          className="dev-select"
          aria-label="时间戳单位"
          value={unit}
          onChange={(event) => setUnit(event.target.value as TimestampUnit)}
        >
          <option value="auto">自动识别</option>
          <option value="seconds">按秒解析</option>
          <option value="milliseconds">按毫秒解析</option>
        </select>
      </div>

      {!converted.ok ? (
        <p className="dev-error-inline" role="alert">{converted.error}</p>
      ) : (
        <div className="dev-kv-grid">
          {rows.map((row) => (
            <div key={row.label} className="dev-kv-row">
              <span className="dev-kv-label">{row.label}</span>
              <code className="dev-kv-value">{row.value}</code>
              <button type="button" className="dev-copy-btn" onClick={() => onCopy(row.label, row.value)}>
                复制
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

function CodecTool({ onCopy }: { onCopy: (label: string, text: string) => void }) {
  const [kind, setKind] = useState<CodecKind>("json");
  const [input, setInput] = useState('{\n  "app": "Icon Manager",\n  "mode": "local"\n}');
  const [output, setOutput] = useState("");
  const [jwtResult, setJwtResult] = useState<JwtDecodeResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  function selectKind(next: CodecKind) {
    setKind(next);
    setError(null);
    setOutput("");
    setJwtResult(null);
  }

  function runJson(mode: "pretty" | "minify") {
    const res = formatJson(input, mode);
    if (!res.ok) {
      setError(res.error);
      return;
    }
    setError(null);
    setOutput(res.data);
  }

  function runBase64Encode(urlSafe: boolean) {
    setError(null);
    setOutput(encodeBase64Utf8(input, urlSafe));
  }

  function runBase64Decode() {
    const res = decodeBase64Utf8(input);
    if (!res.ok) {
      setError(res.error);
      return;
    }
    setError(null);
    setOutput(res.data);
  }

  function runUrlEncode() {
    setError(null);
    setOutput(encodeUrlText(input));
  }

  function runUrlDecode() {
    const res = decodeUrlText(input);
    if (!res.ok) {
      setError(res.error);
      return;
    }
    setError(null);
    setOutput(res.data);
  }

  function runJwtDecode() {
    const res = decodeJwtLocal(input);
    if (!res.ok) {
      setError(res.error);
      setJwtResult(null);
      return;
    }
    setError(null);
    setJwtResult(res.data);
  }

  return (
    <div className="dev-card">
      <div className="dev-inline-group">
        {(
          [
            ["json", "JSON"],
            ["base64", "Base64"],
            ["url", "URL"],
            ["jwt", "JWT"],
          ] as const
        ).map(([value, label]) => (
          <button
            key={value}
            type="button"
            className={kind === value ? "dev-chip-btn is-accent" : "dev-chip-btn"}
            onClick={() => selectKind(value)}
          >
            {label}
          </button>
        ))}
      </div>

      {kind === "jwt" && (
        <p className="dev-muted">仅在本地解码查看 Header 与 Payload，不验证签名与有效性。</p>
      )}

      <textarea
        className="dev-textarea dev-mono"
        rows={4}
        aria-label="编解码输入内容"
        placeholder={
          kind === "json"
            ? "粘贴 JSON 文本…"
            : kind === "base64"
              ? "输入原文（UTF-8）或 Base64 / Base64URL…"
              : kind === "url"
                ? "输入待编码或解码的 URL 内容…"
                : "粘贴三段式 JWT（header.payload.signature）…"
        }
        value={input}
        onChange={(event) => setInput(event.target.value)}
      />

      <div className="dev-inline-group">
        {kind === "json" && (
          <>
            <button type="button" className="dev-chip-btn is-accent" onClick={() => runJson("pretty")}>格式化</button>
            <button type="button" className="dev-chip-btn" onClick={() => runJson("minify")}>压缩单行</button>
          </>
        )}
        {kind === "base64" && (
          <>
            <button type="button" className="dev-chip-btn is-accent" onClick={() => runBase64Encode(false)}>编码</button>
            <button type="button" className="dev-chip-btn" onClick={() => runBase64Encode(true)}>URL-safe 编码</button>
            <button type="button" className="dev-chip-btn" onClick={runBase64Decode}>解码</button>
          </>
        )}
        {kind === "url" && (
          <>
            <button type="button" className="dev-chip-btn is-accent" onClick={runUrlEncode}>编码</button>
            <button type="button" className="dev-chip-btn" onClick={runUrlDecode}>解码</button>
          </>
        )}
        {kind === "jwt" && (
          <button type="button" className="dev-chip-btn is-accent" onClick={runJwtDecode}>本地解码</button>
        )}
        <button
          type="button"
          className="dev-chip-btn"
          onClick={() => {
            setInput("");
            setOutput("");
            setJwtResult(null);
            setError(null);
          }}
        >
          清空
        </button>
      </div>

      {error && <p className="dev-error-inline" role="alert">{error}</p>}

      {kind !== "jwt" && output && (
        <div className="dev-output-wrap">
          <div className="dev-output-head">
            <span className="dev-muted">结果</span>
            <button type="button" className="dev-copy-btn" onClick={() => onCopy("处理结果", output)}>
              复制结果
            </button>
          </div>
          <pre className="dev-output">{output}</pre>
        </div>
      )}

      {kind === "jwt" && jwtResult && (
        <div className="dev-jwt-stack">
          <div className="dev-output-wrap">
            <div className="dev-output-head">
              <span className="dev-muted">Header</span>
              <button type="button" className="dev-copy-btn" onClick={() => onCopy("JWT Header", jwtResult.headerJson)}>
                复制
              </button>
            </div>
            <pre className="dev-output">{jwtResult.headerJson}</pre>
          </div>
          <div className="dev-output-wrap">
            <div className="dev-output-head">
              <span className="dev-muted">Payload</span>
              <button type="button" className="dev-copy-btn" onClick={() => onCopy("JWT Payload", jwtResult.payloadJson)}>
                复制
              </button>
            </div>
            <pre className="dev-output">{jwtResult.payloadJson}</pre>
          </div>
          {jwtResult.timingHints.length > 0 && (
            <div className="dev-kv-grid">
              {jwtResult.timingHints.map((hint) => (
                <div key={hint.claim} className="dev-kv-row">
                  <span className="dev-kv-label">{hint.label}</span>
                  <code className="dev-kv-value">{hint.localText} ({hint.isoText})</code>
                </div>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
}

function SnippetsTool({
  onCopy,
  onFeedback,
}: {
  onCopy: (label: string, text: string) => void;
  onFeedback: (feedback: Feedback | null) => void;
}) {
  const [snippets, setSnippets] = useState<SnippetEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [query, setQuery] = useState("");
  const [editingId, setEditingId] = useState<string | null>(null);
  const [formOpen, setFormOpen] = useState(false);
  const [title, setTitle] = useState("");
  const [tag, setTag] = useState("");
  const [content, setContent] = useState("");
  const [saving, setSaving] = useState(false);
  const [deletingTarget, setDeletingTarget] = useState<SnippetEntry | null>(null);

  const loadList = useCallback(async () => {
    setLoading(true);
    try {
      const items = await listSnippets();
      setSnippets(items);
    } catch (error) {
      onFeedback({ tone: "error", message: catalogError(error).message });
    } finally {
      setLoading(false);
    }
  }, [onFeedback]);

  useEffect(() => {
    void loadList();
  }, [loadList]);

  function openCreate() {
    setEditingId(null);
    setTitle("");
    setTag("");
    setContent("");
    setFormOpen(true);
    onFeedback(null);
  }

  function openEdit(item: SnippetEntry) {
    setEditingId(item.id);
    setTitle(item.title);
    setTag(item.tag ?? "");
    setContent(item.content);
    setFormOpen(true);
    onFeedback(null);
  }

  async function submitForm() {
    if (saving) return;
    setSaving(true);
    onFeedback(null);
    const normalizedTag = tag.trim() || null;
    try {
      if (editingId) {
        const updated = await updateSnippet(editingId, title, content, normalizedTag);
        setSnippets((current) => current.map((item) => (item.id === updated.id ? updated : item)));
        onFeedback({ tone: "success", message: `已更新片段「${updated.title}」。` });
      } else {
        const created = await createSnippet(title, content, normalizedTag);
        setSnippets((current) => [...current, created]);
        onFeedback({ tone: "success", message: `已保存片段「${created.title}」。` });
      }
      setFormOpen(false);
      setEditingId(null);
    } catch (error) {
      onFeedback({ tone: "error", message: catalogError(error).message });
    } finally {
      setSaving(false);
    }
  }

  async function confirmDelete() {
    if (!deletingTarget || saving) return;
    setSaving(true);
    onFeedback(null);
    try {
      await deleteSnippet(deletingTarget.id);
      setSnippets((current) => current.filter((item) => item.id !== deletingTarget.id));
      if (editingId === deletingTarget.id) {
        setFormOpen(false);
        setEditingId(null);
      }
      onFeedback({ tone: "info", message: `已删除片段「${deletingTarget.title}」。` });
      setDeletingTarget(null);
    } catch (error) {
      onFeedback({ tone: "error", message: catalogError(error).message });
    } finally {
      setSaving(false);
    }
  }

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return snippets;
    return snippets.filter((item) =>
      item.title.toLowerCase().includes(q)
      || item.content.toLowerCase().includes(q)
      || (item.tag ?? "").toLowerCase().includes(q),
    );
  }, [query, snippets]);

  return (
    <div className="dev-card">
      <div className="dev-snippet-toolbar">
        <input
          type="search"
          className="dev-input"
          aria-label="搜索片段"
          placeholder="搜索标题、标签或片段内容…"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
        />
        <button type="button" className="dev-chip-btn is-accent" onClick={openCreate}>
          <PlusIcon width={13} height={13} />
          新增片段
        </button>
      </div>
      <p className="dev-muted">仅保存并一键复制纯文本到本地配置，绝不执行任何终端或 Shell 命令。</p>

      {formOpen && (
        <form
          className="dev-snippet-form"
          onSubmit={(event) => {
            event.preventDefault();
            void submitForm();
          }}
        >
          <div className="dev-field-row">
            <input
              type="text"
              className="dev-input"
              maxLength={60}
              aria-label="片段标题"
              placeholder="标题（1～60 字符）"
              value={title}
              onChange={(event) => setTitle(event.target.value)}
              required
            />
            <input
              type="text"
              className="dev-input dev-tag-input"
              maxLength={24}
              aria-label="片段标签（可选）"
              placeholder="标签（可选，如 Git / Prompt）"
              value={tag}
              onChange={(event) => setTag(event.target.value)}
            />
          </div>
          <textarea
            className="dev-textarea dev-mono"
            rows={3}
            maxLength={8192}
            aria-label="片段内容"
            placeholder="输入常用命令或 Prompt 文本…"
            value={content}
            onChange={(event) => setContent(event.target.value)}
            required
          />
          <div className="dev-inline-group">
            <button type="submit" className="dev-chip-btn is-accent" disabled={saving}>
              {saving ? "保存中…" : editingId ? "保存修改" : "保存到本地"}
            </button>
            <button
              type="button"
              className="dev-chip-btn"
              disabled={saving}
              onClick={() => {
                setFormOpen(false);
                setEditingId(null);
              }}
            >
              取消
            </button>
          </div>
        </form>
      )}

      {loading ? (
        <p className="dev-muted">正在读取本地片段…</p>
      ) : filtered.length === 0 ? (
        <p className="dev-muted">{snippets.length === 0 ? "还没有保存片段，点击上方「新增片段」开始记录。" : "没有匹配的片段。"}</p>
      ) : (
        <ul className="dev-snippet-list">
          {filtered.map((item) => (
            <li key={item.id} className="dev-snippet-item">
              <div className="dev-snippet-head">
                <div className="dev-snippet-title-wrap">
                  <strong>{item.title}</strong>
                  {item.tag && <span className="dev-tag-badge">{item.tag}</span>}
                </div>
                <div className="dev-inline-group">
                  <button
                    type="button"
                    className="dev-copy-btn"
                    onClick={() => onCopy(`片段「${item.title}」`, item.content)}
                  >
                    复制
                  </button>
                  <button
                    type="button"
                    className="dev-icon-btn"
                    aria-label={`编辑 ${item.title}`}
                    title="编辑"
                    onClick={() => openEdit(item)}
                  >
                    <PencilIcon width={13} height={13} />
                  </button>
                  <button
                    type="button"
                    className="dev-icon-btn is-danger"
                    aria-label={`删除 ${item.title}`}
                    title="删除"
                    onClick={() => setDeletingTarget(item)}
                  >
                    <TrashIcon width={13} height={13} />
                  </button>
                </div>
              </div>
              <pre className="dev-snippet-preview">{item.content}</pre>
            </li>
          ))}
        </ul>
      )}

      <ConfirmDialog
        open={deletingTarget !== null}
        title="删除这个片段？"
        description={deletingTarget ? `确定删除「${deletingTarget.title}」吗？删除后无法恢复。` : ""}
        cancelLabel="保留"
        confirmLabel="删除"
        tone="danger"
        busy={saving}
        onConfirm={() => void confirmDelete()}
        onCancel={() => setDeletingTarget(null)}
      />
    </div>
  );
}

function UuidAndColorTool({ onCopy }: { onCopy: (label: string, text: string) => void }) {
  const [uppercase, setUppercase] = useState(false);
  const [hyphens, setHyphens] = useState(true);
  const [uuids, setUuids] = useState<string[]>(() => generateUuids(1, { uppercase: false, hyphens: true }));

  const [colorInput, setColorInput] = useState("#D9B66A");
  const parsedColor = useMemo(() => parseColor(colorInput), [colorInput]);
  const colorOutputs = useMemo(
    () => (parsedColor.ok ? formatColorOutputs(parsedColor.data) : null),
    [parsedColor],
  );

  function regenerate(count: number) {
    setUuids(generateUuids(count, { uppercase, hyphens }));
  }

  return (
    <div className="dev-split-cards">
      <div className="dev-card">
        <strong className="dev-section-title">UUID v4 生成器</strong>
        <div className="dev-inline-group">
          <button type="button" className="dev-chip-btn is-accent" onClick={() => regenerate(1)}>生成 1 个</button>
          <button type="button" className="dev-chip-btn" onClick={() => regenerate(5)}>批量 5 个</button>
          <label className="dev-check-label">
            <input
              type="checkbox"
              checked={uppercase}
              onChange={(event) => {
                const next = event.target.checked;
                setUppercase(next);
                setUuids(generateUuids(uuids.length, { uppercase: next, hyphens }));
              }}
            />
            大写
          </label>
          <label className="dev-check-label">
            <input
              type="checkbox"
              checked={hyphens}
              onChange={(event) => {
                const next = event.target.checked;
                setHyphens(next);
                setUuids(generateUuids(uuids.length, { uppercase, hyphens: next }));
              }}
            />
            连字符
          </label>
          {uuids.length > 1 && (
            <button type="button" className="dev-copy-btn" onClick={() => onCopy("全部 UUID", uuids.join("\n"))}>
              复制全部
            </button>
          )}
        </div>
        <div className="dev-kv-grid">
          {uuids.map((id) => (
            <div key={id} className="dev-kv-row">
              <code className="dev-kv-value">{id}</code>
              <button type="button" className="dev-copy-btn" onClick={() => onCopy("UUID", id)}>
                复制
              </button>
            </div>
          ))}
        </div>
      </div>

      <div className="dev-card">
        <strong className="dev-section-title">颜色值转换（HEX / RGB / HSL）</strong>
        <div className="dev-field-row">
          <input
            type="color"
            className="dev-color-picker"
            aria-label="选择颜色"
            value={colorOutputs?.hex ?? "#d9b66a"}
            onChange={(event) => setColorInput(event.target.value.toUpperCase())}
          />
          <input
            type="text"
            className="dev-input dev-mono"
            aria-label="颜色值输入"
            placeholder="#D9B66A、rgb(217, 182, 106) 或 hsl(41, 60%, 63%)"
            value={colorInput}
            onChange={(event) => setColorInput(event.target.value)}
          />
        </div>
        {!parsedColor.ok || !colorOutputs ? (
          <p className="dev-error-inline" role="alert">{parsedColor.ok ? "无效颜色" : parsedColor.error}</p>
        ) : (
          <div className="dev-color-preview-wrap">
            <div className="dev-color-swatch" style={{ backgroundColor: colorOutputs.cssColor }} aria-hidden="true" />
            <div className="dev-kv-grid">
              {(
                [
                  ["HEX", colorOutputs.hexWithAlpha],
                  ["RGB(A)", colorOutputs.rgb],
                  ["HSL(A)", colorOutputs.hsl],
                ] as const
              ).map(([label, value]) => (
                <div key={label} className="dev-kv-row">
                  <span className="dev-kv-label">{label}</span>
                  <code className="dev-kv-value">{value}</code>
                  <button type="button" className="dev-copy-btn" onClick={() => onCopy(label, value)}>
                    复制
                  </button>
                </div>
              ))}
            </div>
          </div>
        )}
      </div>
    </div>
  );
}

export function DeveloperTools({ focus, keyOrbitAvailable }: { focus: FocusTimerController; keyOrbitAvailable: boolean }) {
  const [subTool, setSubTool] = useState<SubTool>("timestamp");
  const [feedback, setFeedback] = useState<Feedback | null>(null);
  const copyTimerRef = useRef<number | undefined>(undefined);

  useEffect(() => {
    return () => {
      window.clearTimeout(copyTimerRef.current);
    };
  }, []);

  const handleCopy = useCallback((label: string, text: string) => {
    void copyText(text).then((ok) => {
      window.clearTimeout(copyTimerRef.current);
      setFeedback(
        ok
          ? { tone: "success", message: `已复制${label}到剪贴板。` }
          : { tone: "error", message: `无法复制${label}，请手动选中复制。` },
      );
      copyTimerRef.current = window.setTimeout(() => {
        setFeedback((current) => (current?.tone === "success" ? null : current));
      }, 2200);
    });
  }, []);

  return (
    <div className="dev-tools">
      <FocusControlBar focus={focus} />
      {keyOrbitAvailable ? <KeyOrbitPreview /> : (
        <section className="dev-card" aria-label="按键环绕预览">
          <strong className="dev-section-title">按键环绕</strong>
          <p className="dev-muted">请切换到悬浮球模式，并在球收起时打开效率工具。</p>
        </section>
      )}

      <div className="dev-subtabs" role="tablist" aria-label="开发微工具">
        {(
          [
            ["timestamp", "时间戳互转"],
            ["codec", "编解码 / JSON / JWT"],
            ["snippets", "片段本"],
            ["uuidColor", "UUID & 颜色"],
          ] as const
        ).map(([id, label]) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={subTool === id}
            className={subTool === id ? "dev-subtab is-active" : "dev-subtab"}
            onClick={() => {
              setSubTool(id);
              setFeedback(null);
            }}
          >
            {label}
          </button>
        ))}
      </div>

      <FeedbackBanner feedback={feedback} onDismiss={() => setFeedback(null)} />

      {subTool === "timestamp" && <TimestampTool onCopy={handleCopy} />}
      {subTool === "codec" && <CodecTool onCopy={handleCopy} />}
      {subTool === "snippets" && <SnippetsTool onCopy={handleCopy} onFeedback={setFeedback} />}
      {subTool === "uuidColor" && <UuidAndColorTool onCopy={handleCopy} />}
    </div>
  );
}
