import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { clearMocks, mockConvertFileSrc } from "@tauri-apps/api/mocks";
import { afterEach, vi } from "vitest";
import { initI18n } from "../i18n";

vi.mock("@tauri-apps/api/window", async () => {
  const { windowMock } = await import("./windowMock");
  return { getCurrentWindow: () => windowMock };
});

vi.mock("@tauri-apps/api/webview", async () => {
  const { webviewMock } = await import("./webviewMock");
  return { getCurrentWebview: () => webviewMock };
});

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn(), save: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({
  revealItemInDir: vi.fn(() => Promise.resolve()),
  openPath: vi.fn(() => Promise.resolve()),
  openUrl: vi.fn(() => Promise.resolve()),
}));
vi.mock("@tauri-apps/plugin-log", () => ({ error: vi.fn(() => Promise.resolve()) }));

initI18n("en");
mockConvertFileSrc("windows");

// jsdom does not implement scrollTo; the router calls it on navigation.
window.scrollTo = vi.fn() as unknown as typeof window.scrollTo;

afterEach(() => {
  cleanup();
  clearMocks();
  mockConvertFileSrc("windows");
  vi.clearAllMocks();
  vi.restoreAllMocks();
  document.documentElement.className = "";
  initI18n("en");
});
