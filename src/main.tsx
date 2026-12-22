import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { syncSystemTheme } from "@/lib/theme";
import "./index.css";

syncSystemTheme();
if ("__TAURI_INTERNALS__" in window) document.documentElement.dataset.tauri = "";

// Plain-browser preview with fake data (dev only, never in the Tauri app).
if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) {
  const { installDevMock } = await import("./dev-mock");
  installDevMock();
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
