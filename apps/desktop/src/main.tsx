import React from "react";
import ReactDOM from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { isTauri } from "@tauri-apps/api/core";
import App from "./App";
import { TrayPopup } from "./components/TrayPopup";
import "./index.css";

const isTray = isTauri() && getCurrentWindow().label === "tray-popup";
if (isTray) document.documentElement.classList.add("tray-window");

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    {isTray ? <TrayPopup /> : <App />}
  </React.StrictMode>,
);
