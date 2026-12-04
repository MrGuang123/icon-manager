import { useEffect, useId, useRef, useState } from "react";
import {
  catalogError,
  managedIconLargePreview,
  normalizeManagedIcon,
  type LargeIconPreview,
} from "../catalog";
import { Button } from "./Button";
import { FeedbackBanner } from "./FeedbackBanner";
import { SparkIcon, XIcon } from "./Icons";

const PREVIEW_SIZES = [16, 32, 64, 128] as const;

type IconPreviewModalProps = {
  open: boolean;
  appId?: string;
  iconId: string | null;
  iconName: string;
  onNormalized?: (iconName: string) => Promise<void>;
  onClose: () => void;
};

export function paddingAssessment(contentRatio: number | null): {
  kind: "oversized" | "undersized" | "normal";
  label: string;
  detail: string;
} | null {
  if (contentRatio === null || contentRatio <= 0) return null;
  if (contentRatio > 0.92) {
    return {
      kind: "oversized",
      label: "偏大",
      detail: "主体几乎铺满画布，在 Finder 和程序坞里会和其他图标大小不一致",
    };
  }
  if (contentRatio < 0.72) {
    return {
      kind: "undersized",
      label: "偏小",
      detail: "四周透明留白过多，在 Finder 和程序坞里会显得比其他图标偏小",
    };
  }
  return {
    kind: "normal",
    label: "比例适中",
    detail: "主体占比接近 macOS 图标网格标准",
  };
}

export function IconPreviewModal({
  open,
  appId,
  iconId,
  iconName,
  onNormalized,
  onClose,
}: IconPreviewModalProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const closeButtonRef = useRef<HTMLButtonElement>(null);
  const titleId = useId();
  const [backdrop, setBackdrop] = useState<"dark" | "light">("dark");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [data, setData] = useState<LargeIconPreview | null>(null);
  const [applySquircle, setApplySquircle] = useState(true);
  const [normalizing, setNormalizing] = useState(false);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open) {
      if (!dialog.open) dialog.showModal();
      closeButtonRef.current?.focus();
    } else if (dialog.open) {
      dialog.close();
    }
  }, [open]);

  useEffect(() => {
    if (!open || !iconId) {
      setData(null);
      setError(null);
      return;
    }
    let cancelled = false;
    setLoading(true);
    setError(null);
    void managedIconLargePreview(iconId)
      .then((result) => {
        if (cancelled) return;
        setData(result);
        setApplySquircle(result.isOpaque);
      })
      .catch((err) => {
        if (!cancelled) setError(catalogError(err).message);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [open, iconId]);

  async function handleNormalize() {
    if (!appId || !iconId || normalizing) return;
    setNormalizing(true);
    setError(null);
    try {
      const updated = await normalizeManagedIcon(
        appId,
        iconId,
        data?.isOpaque ? applySquircle : false,
      );
      const created = updated.icons.find((item) => item.id !== iconId && item.name.includes("（规范）"));
      await onNormalized?.(created?.name ?? `${data?.name ?? iconName}（规范）`);
      onClose();
    } catch (err) {
      setError(catalogError(err).message);
    } finally {
      setNormalizing(false);
    }
  }

  const ratioPercent = data ? Math.round(data.contentRatio * 100) : null;
  const assessment = paddingAssessment(data?.contentRatio ?? null);

  return (
    <dialog
      ref={dialogRef}
      className="preview-dialog"
      aria-labelledby={titleId}
      onCancel={(event) => {
        event.preventDefault();
        if (!normalizing) onClose();
      }}
      onClick={(event) => {
        if (event.target === event.currentTarget && !normalizing) onClose();
      }}
    >
      <div className="preview-modal-card">
        <header className="preview-modal-head">
          <div className="min-w-0">
            <h2 id={titleId} className="preview-modal-title">
              {data?.name ?? iconName}
            </h2>
            <div className="preview-modal-meta">
              {data ? (
                <>
                  <span>原图 {data.width} × {data.height}</span>
                  <span>主体占比 {ratioPercent}%</span>
                  {assessment ? (
                    <span className={`ratio-pill ratio-${assessment.kind}`} title={assessment.detail}>
                      {assessment.label}
                    </span>
                  ) : null}
                </>
              ) : (
                <span>忠实预览（与写入 Finder 一致）</span>
              )}
            </div>
          </div>
          <div className="preview-modal-controls">
            <div className="backdrop-toggle" role="group" aria-label="预览背景">
              <button
                type="button"
                className={backdrop === "dark" ? "is-active" : ""}
                onClick={() => setBackdrop("dark")}
              >
                深底
              </button>
              <button
                type="button"
                className={backdrop === "light" ? "is-active" : ""}
                onClick={() => setBackdrop("light")}
              >
                浅底
              </button>
            </div>
            <Button
              ref={closeButtonRef}
              size="icon-sm"
              variant="ghost"
              aria-label="关闭大图预览"
              title="关闭（Esc）"
              disabled={normalizing}
              onClick={onClose}
            >
              <XIcon width={16} height={16} />
            </Button>
          </div>
        </header>

        {error ? <FeedbackBanner feedback={{ tone: "error", message: error }} /> : null}

        <div className={`preview-stage is-${backdrop}`}>
          {loading ? (
            <span className="skeleton h-64 w-64 rounded-3xl" aria-label="正在生成大图预览" />
          ) : data ? (
            <div className="preview-stage-inner">
              <div className="preview-hero-wrap">
                <img src={data.previewDataUrl} alt="" className="preview-hero-img" />
                <span className="preview-size-label">256 pt（512px）</span>
              </div>
              <div className="preview-size-strip" aria-label="多尺寸预览">
                {PREVIEW_SIZES.map((size) => (
                  <div key={size} className="preview-size-item">
                    <div className="preview-size-box">
                      <img
                        src={data.previewDataUrl}
                        alt=""
                        style={{ width: size, height: size }}
                      />
                    </div>
                    <span className="preview-size-label">{size} px</span>
                  </div>
                ))}
              </div>
            </div>
          ) : null}
        </div>

        {appId && iconId && data ? (
          <div className="preview-normalize-bar">
            <div className="min-w-0 flex-1">
              <p className="preview-normalize-title">规范到 macOS 图标网格</p>
              <p className="hint-text">
                生成一份 1024×1024 透明边距副本（主体占 83%），作为新图标加入图标库，原图保持不变。
              </p>
              {data.isOpaque ? (
                <label className="preview-squircle-check">
                  <input
                    type="checkbox"
                    checked={applySquircle}
                    disabled={normalizing}
                    onChange={(event) => setApplySquircle(event.target.checked)}
                  />
                  <span>加系统圆角遮罩（检测到原图无透明通道）</span>
                </label>
              ) : null}
            </div>
            <Button
              size="sm"
              variant={assessment?.kind === "normal" ? "secondary" : "primary"}
              disabled={normalizing}
              onClick={() => void handleNormalize()}
            >
              {normalizing ? <span className="spinner" aria-hidden="true" /> : <SparkIcon width={14} height={14} />}
              {normalizing ? "正在生成…" : "生成规范副本"}
            </Button>
          </div>
        ) : null}
      </div>
    </dialog>
  );
}
