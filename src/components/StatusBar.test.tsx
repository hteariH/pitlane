import { screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { IDLE_MOD, IDLE_ONLINE, mockBackend } from "../test/backend";
import { renderApp } from "../test/render";

describe("StatusBar", () => {
  it("shows progress while scanning", async () => {
    mockBackend({}, { scan: { running: true, done: 12, total: 80, cars: 0, tracks: 0, error: null } });
    renderApp();
    expect(await screen.findByText("Scanning content… 12/80")).toBeInTheDocument();
  });

  it("shows indexed counts when idle", async () => {
    mockBackend({}, { scan: { running: false, done: 80, total: 80, cars: 70, tracks: 10, error: null } });
    renderApp();
    expect(await screen.findByText("70 cars · 10 tracks")).toBeInTheDocument();
  });

  it("shows scan errors", async () => {
    mockBackend({}, { scan: { running: false, done: 0, total: 0, cars: 0, tracks: 0, error: "I/O error: denied" } });
    renderApp();
    expect(await screen.findByText("Content scan failed: I/O error: denied")).toBeInTheDocument();
  });

  it("shows mod unpacking before the total is known", async () => {
    mockBackend({}, { modStatus: { ...IDLE_MOD, phase: "unpacking" } });
    renderApp();
    expect(await screen.findByText("Unpacking mods…")).toBeInTheDocument();
  });

  it("shows mod progress over a running scan", async () => {
    mockBackend(
      {},
      {
        scan: { running: true, done: 12, total: 80, cars: 0, tracks: 0, error: null },
        modStatus: { ...IDLE_MOD, phase: "installing", done: 2, total: 5 },
      },
    );
    renderApp();
    expect(await screen.findByText("Installing mods… 2/5")).toBeInTheDocument();
    expect(screen.queryByText("Scanning content… 12/80")).not.toBeInTheDocument();
  });

  it("shows online pinging progress when idle", async () => {
    mockBackend({}, { onlineStatus: { ...IDLE_ONLINE, pinging: true, pinged: 14, total: 50 } });
    renderApp();
    expect(await screen.findByText("Pinging servers… 14/50")).toBeInTheDocument();
  });

  it("shows CSP download and install progress", async () => {
    mockBackend(
      {},
      {
        cspJobStatus: {
          phase: "downloading",
          version: "0.2.11",
          downloadedKb: 51_200,
          totalKb: 121_979,
          error: null,
        },
      },
    );
    renderApp();
    expect(await screen.findByText("Downloading CSP v0.2.11… 50.0 / 119.1 MB")).toBeInTheDocument();
  });

  it("says Ready before any scan", async () => {
    mockBackend();
    renderApp();
    expect(await screen.findByText("Ready")).toBeInTheDocument();
  });
});
