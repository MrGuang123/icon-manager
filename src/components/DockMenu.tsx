import { useState } from "react";

export type DockMenuState = {
  appId: string;
  x: number;
  y: number;
  force: boolean;
};

type DockMenuProps = {
  menu: DockMenuState;
  onQuit: (appId: string, force: boolean) => void;
};

export function DockMenu({ menu, onQuit }: DockMenuProps) {
  const [hover, setHover] = useState(false);
  const [pressed, setPressed] = useState(false);

  return (
    <div className="dock-menu" role="menu" style={{ left: menu.x, top: menu.y }}>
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
        onClick={() => onQuit(menu.appId, menu.force)}
      >
        {menu.force ? "强制退出" : "退出"}
      </button>
    </div>
  );
}
