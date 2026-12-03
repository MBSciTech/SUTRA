import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "@/app/App";
import {
  applyDocumentTheme,
  loadSavedTheme,
} from "@/services/settings/themeService";
import "@/themes/tokens.css";
import "@/themes/light.css";
import "@/themes/dark.css";
import "@/themes/global.css";

applyDocumentTheme(loadSavedTheme());

const rootElement = document.getElementById("root");

if (!rootElement) {
  throw new Error("Root element #root was not found in index.html");
}

createRoot(rootElement).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
