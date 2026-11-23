import React from "react";
import ReactDOM from "react-dom/client";
import { Dock } from "./Dock";
import "./index.css";

document.documentElement.classList.add("dock-surface");

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <Dock />
  </React.StrictMode>,
);
