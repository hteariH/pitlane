import { open } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { IDLE_MOD, mockBackend } from "../test/backend";
import { defaultDriveSetup, sampleCars, sampleServerDetails, sampleServers, sampleTracks } from "../test/fixtures";
import { renderApp } from "../test/render";

const withGame = { acRoot: "D:\\AC" };
const data = { cars: sampleCars, tracks: sampleTracks };

async function openPalette() {
  await userEvent.keyboard("{Control>}k{/Control}");
  return screen.findByRole("dialog", { name: "Command palette" });
}

describe("CommandPalette", () => {
  it("opens with Ctrl+K and closes with Escape", async () => {
    mockBackend(withGame, data);
    renderApp("/settings");
    await screen.findByRole("heading", { name: "Settings" });
    await openPalette();
    expect(screen.getByLabelText("Type a command or search…")).toHaveFocus();
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("dialog", { name: "Command palette" })).not.toBeInTheDocument();
  });

  it("navigates with a command", async () => {
    mockBackend(withGame, data);
    const { router } = renderApp("/settings");
    await screen.findByRole("heading", { name: "Settings" });
    await openPalette();
    await userEvent.type(screen.getByLabelText("Type a command or search…"), "library");
    const options = within(screen.getByRole("listbox")).getAllByRole("option");
    expect(options[0]).toHaveTextContent("Go to Library");
    expect(options[0]).toHaveAttribute("aria-selected", "true");
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(router.state.location.pathname).toBe("/library"));
    expect(screen.queryByRole("dialog", { name: "Command palette" })).not.toBeInTheDocument();
  });

  it("picks a car into the drive setup", async () => {
    const backend = mockBackend(withGame, data);
    const { router } = renderApp("/settings");
    await screen.findByRole("heading", { name: "Settings" });
    await openPalette();
    await userEvent.type(screen.getByLabelText("Type a command or search…"), "porsche");
    await userEvent.click(await screen.findByRole("option", { name: "Porsche 911 GT3 R" }));
    await waitFor(() => expect(backend.state.driveSetup.carId).toBe("ks_porsche_911_gt3_r"));
    await waitFor(() => expect(router.state.location.pathname).toBe("/drive"));
  });

  it("moves the selection with arrows and opens the game folder", async () => {
    mockBackend(withGame, data);
    renderApp("/settings");
    await screen.findByRole("heading", { name: "Settings" });
    await openPalette();
    await userEvent.type(screen.getByLabelText("Type a command or search…"), "folder");
    expect(screen.getByRole("option", { name: "Open game folder" })).toHaveAttribute("aria-selected", "true");
    await userEvent.keyboard("{ArrowDown}{ArrowUp}{Enter}");
    expect(revealItemInDir).toHaveBeenCalledWith("D:\\AC");
  });

  it("restores the last setup", async () => {
    const restored = { ...defaultDriveSetup, carId: "ks_mazda_mx5_cup", trackId: "spa" };
    const backend = mockBackend(withGame, {
      ...data,
      recentSetups: [{ setup: restored, carName: "Mazda MX-5 Cup", trackName: "Spa-Francorchamps", lastUsed: 1, bestLapMs: null }],
    });
    renderApp("/settings");
    await screen.findByRole("heading", { name: "Settings" });
    await openPalette();
    await userEvent.click(await screen.findByRole("option", { name: "Restore last setup" }));
    await waitFor(() => expect(backend.state.driveSetup).toEqual(restored));
  });

  it("installs a mod from an archive", async () => {
    vi.mocked(open).mockResolvedValueOnce(["C:\\dl\\pack.zip"]);
    const backend = mockBackend(withGame, data);
    const { router } = renderApp("/settings");
    await screen.findByRole("heading", { name: "Settings" });
    await openPalette();
    await userEvent.type(screen.getByLabelText("Type a command or search…"), "install");
    const options = within(screen.getByRole("listbox")).getAllByRole("option");
    expect(options.map((o) => o.textContent)).toEqual(["Install mod…"]);
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(router.state.location.pathname).toBe("/mods"));
    await waitFor(() => expect(backend.state.analyzed).toEqual([["C:\\dl\\pack.zip"]]));
    expect(await screen.findByRole("progressbar", { name: "Unpacking files" })).toBeInTheDocument();
  });

  it("offers Install mod only with a game folder", async () => {
    mockBackend({}, data);
    renderApp("/settings");
    await screen.findByRole("heading", { name: "Settings" });
    await openPalette();
    await userEvent.type(screen.getByLabelText("Type a command or search…"), "install");
    expect(screen.queryByRole("option", { name: "Install mod…" })).not.toBeInTheDocument();
  });

  it("does not start an analysis while a mod job is busy", async () => {
    const backend = mockBackend(withGame, { ...data, modStatus: { ...IDLE_MOD, phase: "installing" } });
    const { router } = renderApp("/settings");
    await screen.findByRole("heading", { name: "Settings" });
    await openPalette();
    await userEvent.type(screen.getByLabelText("Type a command or search…"), "install");
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(router.state.location.pathname).toBe("/mods"));
    expect(await screen.findByRole("progressbar", { name: "Installing" })).toBeInTheDocument();
    expect(open).not.toHaveBeenCalled();
    expect(backend.state.analyzed).toEqual([]);
  });

  it("finds an online server and opens it on the Online page", async () => {
    mockBackend(withGame, { ...data, servers: sampleServers, serverDetails: sampleServerDetails });
    const { router } = renderApp("/settings");
    await screen.findByRole("heading", { name: "Settings" });
    await openPalette();
    await userEvent.type(screen.getByLabelText("Type a command or search…"), "MX-5");
    await userEvent.click(await screen.findByRole("option", { name: "Spa MX-5 Cup" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/online"));
    expect(await screen.findByRole("heading", { name: "Spa MX-5 Cup" })).toBeInTheDocument();
  });

  it("is translated", async () => {
    mockBackend({ ...withGame, language: "uk" }, data);
    renderApp("/settings");
    await screen.findByRole("heading", { name: "Налаштування" });
    await userEvent.keyboard("{Control>}k{/Control}");
    expect(await screen.findByRole("dialog", { name: "Палітра команд" })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: "Перейти: Бібліотека" })).toBeInTheDocument();
  });
});
