import { useState } from "react";

export type DockMenuState = {
  appId: string;
  x: number;
  y: number;
  kind: "quit" | "finder";
  force: boolean;
};

type DockMenuProps = {
  menu: DockMenuState;
  onQuit: (appId: string, force: boolean) => void;
  onNewFinderWindow: (appId: string) => void;
};

export function DockMenu({ menu, onQuit, onNewFinderWindow }: DockMenuProps) {
  const [hover, setHover] = useState(false);
  const [pressed, setPressed] = useState(false);

  const label = menu.kind === "finder"
    ? "新建访达窗口"
    : menu.force
      ? "强制退出"
      : "退出";

  return (
    <div
      className={menu.y < 52 ? "dock-menu dock-menu-below" : "dock-menu"}
      role="menu"
      style={{ left: menu.x, top: menu.y }}
    >
      <button
        type="button"
        role="menuitem"
        className={pressed ? "is-pressed" : hover ? "is-hover" : undefined}
        onPointerEnter={() => setHover(true)}
        onPointerLeave={() => {
          setHover(false);
          setPressed(false);
        }}
        onPointerDown={() => setPressed(true)}
        onPointerUp={() => setPressed(false)}
        onClick={() => {
          if (menu.kind === "finder") {
            onNewFinderWindow(menu.appId);
          } else {
            onQuit(menu.appId, menu.force);
          }
        }}
      >
        {label}
      </button>
    </div>
  );
}
