import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { RouterProvider } from "@tanstack/react-router";
import { error as logError } from "@tauri-apps/plugin-log";
import React from "react";
import ReactDOM from "react-dom/client";
import { detectLanguage, initI18n } from "./i18n";
import { createAppRouter } from "./routes";
import "./index.css";

window.addEventListener("error", (e) => void logError(`ui error: ${e.message}`));
window.addEventListener("unhandledrejection", (e) => void logError(`ui unhandled rejection: ${String(e.reason)}`));

initI18n(detectLanguage(navigator.languages));
const queryClient = new QueryClient();
const router = createAppRouter();

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <QueryClientProvider client={queryClient}>
      <RouterProvider router={router} />
    </QueryClientProvider>
  </React.StrictMode>,
);
