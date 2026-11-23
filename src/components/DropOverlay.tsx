import { PlusIcon } from "./Icons";

export function DropOverlay({
  visible,
  title,
  detail,
}: {
  visible: boolean;
  title: string;
  detail: string;
}) {
  return (
    <div className={`drop-overlay ${visible ? "is-visible" : ""}`} aria-hidden={!visible}>
      <div className="drop-card">
        <span className="drop-icon">
          <PlusIcon width={26} height={26} />
        </span>
        <p className="drop-title">{title}</p>
        <p className="drop-detail">{detail}</p>
      </div>
    </div>
  );
}
