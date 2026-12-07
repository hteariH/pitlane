import { open, save } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { mockBackend } from "../test/backend";
import { renderApp } from "../test/render";

describe("SettingsPage", () => {
  it("shows saved values", async () => {
    mockBackend({ language: "en", theme: "light" });
    renderApp("/settings");
    expect(await screen.findByLabelText("Language")).toHaveValue("en");
    expect(screen.getByLabelText("Theme")).toHaveValue("light");
  });

  it("switches theme and persists it", async () => {
    const backend = mockBackend();
    renderApp("/settings");
    await userEvent.selectOptions(await screen.findByLabelText("Theme"), "light");
    await waitFor(() => expect(backend.state.settings.theme).toBe("light"));
    await waitFor(() => expect(document.documentElement).not.toHaveClass("dark"));
  });

  it("switches language to Ukrainian and persists it", async () => {
    const backend = mockBackend();
    renderApp("/settings");
    await userEvent.selectOptions(await screen.findByLabelText("Language"), "uk");
    expect(await screen.findByLabelText("Мова")).toHaveValue("uk");
    expect(backend.state.settings.language).toBe("uk");
  });

  it("stores automatic language as null", async () => {
    const backend = mockBackend({ language: "uk", theme: "dark" });
    renderApp("/settings");
    await userEvent.selectOptions(await screen.findByLabelText("Мова"), "auto");
    await waitFor(() => expect(backend.state.settings.language).toBeNull());
  });

  it("contains the game folder section", async () => {
    mockBackend({ acRoot: "D:\\AC" });
    renderApp("/settings");
    expect(await screen.findByRole("heading", { name: "Game folder" })).toBeInTheDocument();
    expect(await screen.findByText("D:\\AC")).toBeInTheDocument();
  });

  it("saves a custom lobby URL", async () => {
    const backend = mockBackend({ acRoot: "D:\\AC" });
    renderApp("/settings");
    const input = await screen.findByLabelText("Custom lobby URL");
    await userEvent.type(input, "http://127.0.0.1:18080");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(backend.state.settings.lobbyUrl).toBe("http://127.0.0.1:18080"));
  });

  it("exports and imports user data backups with confirmation", async () => {
    vi.mocked(save).mockResolvedValueOnce("C:\\backups\\pitlane-backup.json");
    vi.mocked(open).mockResolvedValueOnce("C:\\backups\\pitlane-backup.json");
    const backend = mockBackend({ acRoot: "D:\\AC" });
    renderApp("/settings");

    await userEvent.click(await screen.findByRole("button", { name: "Export data…" }));
    await waitFor(() => expect(backend.state.exportedPaths).toEqual(["C:\\backups\\pitlane-backup.json"]));
    expect(
      await screen.findByText("Exported — favourites: 3, tags: 2, servers: 1, sessions: 5."),
    ).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Import data…" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Import Pitlane backup?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Import" }));
    await waitFor(() => expect(backend.state.importedPaths).toEqual(["C:\\backups\\pitlane-backup.json"]));
    expect(
      await screen.findByText("Imported — favourites: 3, tags: 2, servers: 1, sessions: 5."),
    ).toBeInTheDocument();
  });

  it("checks for updates and opens logs/backups folders", async () => {
    const backend = mockBackend(
      { acRoot: "D:\\AC" },
      {
        updateStatus: {
          status: "updateAvailable",
          currentVersion: "0.1.0",
          latestVersion: "0.2.0",
          releaseUrl: "https://github.com/example/pitlane/releases/tag/v0.2.0",
          notes: "New release",
        },
      },
    );
    renderApp("/settings");
    expect(await screen.findByText("Pitlane v0.1.0")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Check for updates" }));
    expect(await screen.findByText("Version v0.2.0 is available.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Open release page" }));
    expect(vi.mocked(openUrl)).toHaveBeenCalledWith("https://github.com/example/pitlane/releases/tag/v0.2.0");

    await userEvent.click(screen.getByRole("button", { name: "Open logs folder" }));
    await userEvent.click(screen.getByRole("button", { name: "Open backups folder" }));
    await waitFor(() => expect(backend.state.openedAppDirs).toEqual(["logs", "backups"]));
  });

  it("lets the user pick language and theme on the first-run setup screen", async () => {
    const backend = mockBackend({});
    renderApp("/drive");
    expect(await screen.findByText("Welcome to Pitlane")).toBeInTheDocument();
    await userEvent.selectOptions(screen.getByLabelText("Language"), "uk");
    expect(await screen.findByRole("heading", { name: "Де встановлено Assetto Corsa?" })).toBeInTheDocument();
    await userEvent.selectOptions(screen.getByLabelText("Тема"), "light");
    await waitFor(() => expect(backend.state.settings.theme).toBe("light"));
  });
});
