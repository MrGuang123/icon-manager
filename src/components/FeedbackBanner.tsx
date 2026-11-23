import type { ReactNode } from "react";
import { AlertIcon, CheckCircleIcon, InfoIcon, XIcon } from "./Icons";

export type FeedbackTone = "success" | "error" | "info";

export type Feedback = {
  tone: FeedbackTone;
  message: ReactNode;
};

const ICONS = {
  success: CheckCircleIcon,
  error: AlertIcon,
  info: InfoIcon,
} as const;

export function FeedbackBanner({
  feedback,
  onDismiss,
}: {
  feedback: Feedback | null;
  onDismiss?: () => void;
}) {
  if (!feedback) {
    return null;
  }

  const Icon = ICONS[feedback.tone];

  return (
    <div className={`feedback feedback-${feedback.tone}`} role={feedback.tone === "error" ? "alert" : "status"}>
      <Icon className="feedback-icon" width={17} height={17} />
      <div className="min-w-0 flex-1">{feedback.message}</div>
      {onDismiss ? (
        <button type="button" className="feedback-dismiss" aria-label="关闭提示" title="关闭提示" onClick={onDismiss}>
          <XIcon width={14} height={14} />
        </button>
      ) : null}
    </div>
  );
}
