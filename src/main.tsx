import React from "react";
import ReactDOM from "react-dom/client";
import { Dock } from "./Dock";
import { KeyOrbit } from "./KeyOrbit";
import "./index.css";

const isKeyOrbit = new URLSearchParams(window.location.search).get("view") === "key-orbit";
document.documentElement.classList.add(isKeyOrbit ? "key-orbit-surface" : "dock-surface");

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    {isKeyOrbit ? <KeyOrbit /> : <Dock />}
  </React.StrictMode>,
);
