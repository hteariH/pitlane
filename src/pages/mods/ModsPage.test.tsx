import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { IDLE_MOD, mockBackend } from "../../test/backend";
import { modTrack, readyModStatus, sampleCars, sampleCspInfo, sampleTracks } from "../../test/fixtures";
import { renderApp } from "../../test/render";
import { emitDragDrop, hasDragDropListener } from "../../test/webviewMock";

const withGame = { acRoot: "D:\\AC" };
const data = { cars: sampleCars, tracks: sampleTracks };

describe("ModsPage", () => {
  beforeEach(() => {
    vi.mocked(open).mockReset();
  });

  it("asks for the game folder when none is set", async () => {
    mockBackend({}, data);
    renderApp("/mods");
    expect(await screen.findByRole("heading", { name: "Where is Assetto Corsa installed?" })).toBeInTheDocument();
  });

  it("shows the drop zone and the CSP card", async () => {
    mockBackend(withGame, data);
    renderApp("/mods");
    expect(await screen.findByRole("heading", { name: "Mods" })).toBeInTheDocument();
    expect(screen.getByRole("group", { name: "Drop files here" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Custom Shaders Patch" })).toBeInTheDocument();
    expect(await screen.findByText("Not installed")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Get CSP" }));
    expect(vi.mocked(openUrl)).toHaveBeenCalledWith("https://acstuff.club/patch/");
  });

  it("installs CSP from a local zip, toggles enable/disable, and rolls back with confirmation", async () => {
    vi.mocked(open).mockResolvedValueOnce("C:\\dl\\csp-0.3.1.zip");
    const backend = mockBackend(withGame, { ...data, cspInfo: sampleCspInfo });
    renderApp("/mods");

    expect(await screen.findByText("Enabled · v0.2.11 (build 3462)")).toBeInTheDocument();
    const toggle = screen.getByRole("switch", { name: "Enable Custom Shaders Patch" });
    expect(toggle).toBeChecked();

    // Disable then re-enable CSP.
    await userEvent.click(toggle);
    await waitFor(() => expect(toggle).not.toBeChecked());
    expect(screen.getByText("Disabled · v0.2.11 (build 3462)")).toBeInTheDocument();
    await userEvent.click(toggle);
    await waitFor(() => expect(toggle).toBeChecked());

    // Install an update from a zip archive.
    await userEvent.click(screen.getByRole("button", { name: "Install from zip…" }));
    await waitFor(() => expect(backend.state.cspInstalls).toEqual(["C:\\dl\\csp-0.3.1.zip"]));
    expect(open).toHaveBeenCalledWith({
      multiple: false,
      filters: [{ name: "CSP archive (zip)", extensions: ["zip"] }],
    });
    expect(await screen.findByText("Enabled · v0.3.1 (build 4100)")).toBeInTheDocument();

    // Roll back to an earlier snapshot via the confirmation dialog.
    const backupsList = screen.getByRole("list", { name: "Rollback snapshots" });
    await userEvent.click(
      within(backupsList).getByRole("button", { name: "Rollback to Stock (no CSP) (20261205-090000)" }),
    );
    const dialog = screen.getByRole("alertdialog", { name: "Roll back Custom Shaders Patch?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Rollback" }));
    await waitFor(() => expect(backend.state.cspRollbacks).toEqual(["20261205-090000"]));
    expect(await screen.findByText("Not installed")).toBeInTheDocument();
  });

  it("shows CSP errors and notes external disable", async () => {
    vi.mocked(open).mockResolvedValueOnce("C:\\dl\\bad.zip");
    mockBackend(withGame, {
      ...data,
      cspInfo: {
        installed: true,
        enabled: false,
        version: "0.2.11",
        build: 3462,
        disabledExternally: true,
        backups: [],
      },
      cspError: "close Assetto Corsa before changing Custom Shaders Patch",
    });
    renderApp("/mods");
    expect(
      await screen.findByText("Disabled · v0.2.11 (build 3462) · Disabled externally (dwrite.dll.disabled)"),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Install from zip…" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "close Assetto Corsa before changing Custom Shaders Patch",
    );
  });

  it("loads online CSP versions, downloads selected version with progress, and cancels", async () => {
    const backend = mockBackend(withGame, data);
    renderApp("/mods");
    const select = await screen.findByRole("combobox", { name: "Available CSP version" });
    await waitFor(() => expect(select).toHaveValue("0.2.11"));

    await userEvent.selectOptions(select, "0.3.1");
    await userEvent.click(screen.getByRole("button", { name: "Download & install" }));
    await waitFor(() => expect(backend.state.cspDownloads).toEqual(["0.3.1"]));

    expect(await screen.findByRole("progressbar", { name: "Downloading Custom Shaders Patch" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() =>
      expect(screen.queryByRole("progressbar", { name: "Downloading Custom Shaders Patch" })).not.toBeInTheDocument(),
    );
  });

  it("shows a fallback notice when the CSP version catalog cannot be reached", async () => {
    mockBackend(withGame, { ...data, cspReleasesError: "network offline" });
    renderApp("/mods");
    expect(
      await screen.findByText(
        "Could not load online CSP list (network offline). You can still install from a local zip.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Install from zip…" })).toBeEnabled();
  });

  it("highlights the drop zone while dragging and analyzes dropped paths", async () => {
    const backend = mockBackend(withGame, { ...data, modAfterAnalyze: readyModStatus });
    renderApp("/mods");
    const zone = await screen.findByRole("group", { name: "Drop files here" });
    await waitFor(() => expect(hasDragDropListener()).toBe(true));
    emitDragDrop({ type: "enter", paths: ["C:\\dl\\pack.zip"] });
    await waitFor(() => expect(zone).toHaveAttribute("data-dragging", "true"));
    emitDragDrop({ type: "drop", paths: ["C:\\dl\\pack.zip"] });
    await waitFor(() => expect(backend.state.analyzed).toEqual([["C:\\dl\\pack.zip"]]));
    expect(await screen.findByRole("heading", { name: "Skins" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Cars" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Tracks" })).toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Drop files here" })).not.toBeInTheDocument();
  });

  it("ignores drops while unpacking", async () => {
    const backend = mockBackend(withGame, { ...data, modStatus: { ...IDLE_MOD, phase: "unpacking", done: 1, total: 5 } });
    renderApp("/mods");
    await screen.findByRole("progressbar", { name: "Unpacking files" });
    await waitFor(() => expect(hasDragDropListener()).toBe(true));
    emitDragDrop({ type: "drop", paths: ["C:\\dl\\pack.zip"] });
    await new Promise((r) => setTimeout(r, 50));
    expect(backend.state.analyzed).toEqual([]);
  });

  it("stops listening for drops when the page unmounts", async () => {
    mockBackend(withGame, data);
    const { unmount } = renderApp("/mods");
    await screen.findByRole("group", { name: "Drop files here" });
    await waitFor(() => expect(hasDragDropListener()).toBe(true));
    unmount();
    expect(hasDragDropListener()).toBe(false);
  });

  it("analyzes archives chosen in the picker", async () => {
    vi.mocked(open).mockResolvedValueOnce(["C:\\dl\\a.7z", "C:\\dl\\b.rar"]);
    const backend = mockBackend(withGame, data);
    renderApp("/mods");
    await userEvent.click(await screen.findByRole("button", { name: "Choose archive…" }));
    await waitFor(() => expect(backend.state.analyzed).toEqual([["C:\\dl\\a.7z", "C:\\dl\\b.rar"]]));
    expect(open).toHaveBeenCalledWith({ multiple: true, filters: [{ name: "Archives", extensions: ["zip", "7z", "rar"] }] });
  });

  it("analyzes a chosen folder", async () => {
    vi.mocked(open).mockResolvedValueOnce("C:\\dl\\unpacked");
    const backend = mockBackend(withGame, data);
    renderApp("/mods");
    await userEvent.click(await screen.findByRole("button", { name: "Choose folder…" }));
    await waitFor(() => expect(backend.state.analyzed).toEqual([["C:\\dl\\unpacked"]]));
    expect(open).toHaveBeenCalledWith({ directory: true, multiple: true });
  });

  it("shows conflicts, program files and unrecognised files in the preview", async () => {
    mockBackend(withGame, { ...data, modStatus: readyModStatus });
    renderApp("/mods");
    const replace = await screen.findByRole("combobox", { name: "Action for Formula Hybrid 2024" });
    expect(replace).toHaveValue("replace");
    expect(within(replace).getAllByRole("option").map((o) => o.textContent)).toEqual(["Replace", "Keep existing", "Skip"]);
    expect(screen.getByText(/^Installed: Formula Hybrid · v1\.0 · RSS/)).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Action for Zip Car" })).toHaveValue("install");
    expect(screen.getByRole("heading", { name: "Program files" })).toBeInTheDocument();
    expect(screen.getByText("Zip Pack/zip_car/tool.exe")).toBeInTheDocument();
    expect(screen.getByText("Not recognised, will be skipped (1)")).toBeInTheDocument();
    expect(screen.getByText("Zip Pack/readme.txt")).toBeInTheDocument();
  });

  it("needs a car for every skin before installing, then sends every choice", async () => {
    const backend = mockBackend(withGame, { ...data, modStatus: readyModStatus });
    renderApp("/mods");
    const install = await screen.findByRole("button", { name: "Install" });
    expect(install).toBeDisabled();
    expect(screen.getByText("Choose a car for every skin, or skip it.")).toBeInTheDocument();
    const carSelect = screen.getByRole("combobox", { name: "Car for Blue Livery" });
    // Incoming cars and installed cars are both offered, sorted by name.
    await waitFor(() =>
      expect(within(carSelect).getAllByRole("option").map((o) => o.textContent)).toEqual([
        "Choose a car",
        "Formula Hybrid 2024",
        "Mazda MX-5 Cup",
        "Porsche 911 GT3 R",
        "Zip Car",
      ]),
    );
    await userEvent.selectOptions(carSelect, "zip_car");
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "Action for Formula Hybrid 2024" }), "keep");
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "Action for Zip Raceway" }), "skip");
    expect(install).toBeEnabled();
    await userEvent.click(install);
    await waitFor(() =>
      expect(backend.state.installs).toEqual([
        {
          job: 1,
          choices: [
            { index: 0, action: "install", skinCar: null },
            { index: 1, action: "keep", skinCar: null },
            { index: 2, action: "install", skinCar: "zip_car" },
            { index: 3, action: "skip", skinCar: null },
          ],
        },
      ]),
    );
    expect(await screen.findByText("Installed: 1 · replaced: 0 · kept: 0 · skipped: 0")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "OK" }));
    expect(await screen.findByRole("group", { name: "Drop files here" })).toBeInTheDocument();
    expect(backend.calls.some((c) => c.cmd === "discard_mods")).toBe(true);
  });

  it("allows installing when the skin is skipped", async () => {
    mockBackend(withGame, { ...data, modStatus: readyModStatus });
    renderApp("/mods");
    const install = await screen.findByRole("button", { name: "Install" });
    fireEvent.change(screen.getByRole("combobox", { name: "Action for Blue Livery" }), { target: { value: "skip" } });
    await waitFor(() => expect(install).toBeEnabled());
  });

  it("cancels a preview", async () => {
    const backend = mockBackend(withGame, { ...data, modStatus: readyModStatus });
    renderApp("/mods");
    await screen.findByRole("button", { name: "Install" });
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(await screen.findByRole("group", { name: "Drop files here" })).toBeInTheDocument();
    expect(backend.state.installs).toEqual([]);
  });

  it("shows backups after replacing", async () => {
    mockBackend(withGame, {
      ...data,
      modStatus: {
        ...IDLE_MOD,
        phase: "done",
        result: { installed: 0, replaced: 1, kept: 0, skipped: 0, backupDir: "C:\\Users\\me\\AppData\\Roaming\\Pitlane\\backups\\mods\\20261206-101500" },
      },
    });
    renderApp("/mods");
    expect(await screen.findByText("Installed: 0 · replaced: 1 · kept: 0 · skipped: 0")).toBeInTheDocument();
    expect(
      screen.getByText("Replaced items were moved to C:\\Users\\me\\AppData\\Roaming\\Pitlane\\backups\\mods\\20261206-101500"),
    ).toBeInTheDocument();
  });

  it("shows progress and disables the pickers while unpacking", async () => {
    mockBackend(withGame, { ...data, modStatus: { ...IDLE_MOD, phase: "unpacking", done: 3, total: 10 } });
    renderApp("/mods");
    const bar = await screen.findByRole("progressbar", { name: "Unpacking files" });
    expect(bar).toHaveAttribute("value", "3");
    expect(screen.getByRole("button", { name: "Choose archive…" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Choose folder…" })).toBeDisabled();
  });

  it("explains a failure with a localized message and dismisses it", async () => {
    const backend = mockBackend(withGame, {
      ...data,
      modStatus: { ...IDLE_MOD, phase: "failed", error: { code: "notWritable", detail: "D:\\AC\\content\\cars" } },
    });
    renderApp("/mods");
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(/^Pitlane cannot write to the game folder \(D:\\AC\\content\\cars\)\./);
    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    await waitFor(() => expect(screen.queryByRole("alert")).not.toBeInTheDocument());
    expect(backend.state.mod).toEqual(IDLE_MOD);
  });

  it("shows password-protected archives", async () => {
    mockBackend(withGame, {
      ...data,
      modStatus: { ...IDLE_MOD, phase: "failed", error: { code: "encrypted", detail: "pack.zip" } },
    });
    renderApp("/mods");
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "pack.zip is password-protected. Extract it yourself and drop the folder instead.",
    );
  });

  it("shows a refused start as a bare message", async () => {
    vi.mocked(open).mockResolvedValueOnce(["C:\\dl\\pack.zip"]);
    mockBackend(withGame, { ...data, analyzeError: "another mod operation is running" });
    renderApp("/mods");
    await userEvent.click(await screen.findByRole("button", { name: "Choose archive…" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(/^another mod operation is running$/);
  });

  it("lists installed mods and disabled items", async () => {
    mockBackend(withGame, {
      cars: sampleCars,
      tracks: [...sampleTracks, modTrack],
      disabled: [{ kind: "car", id: "old_mod", name: "Old Mod" }],
    });
    renderApp("/mods");
    const list = await screen.findByRole("list", { name: "Installed mods" });
    await waitFor(() =>
      expect(within(list).getAllByRole("listitem").map((li) => within(li).getByRole("switch").getAttribute("aria-label"))).toEqual([
        "Enabled: Formula Hybrid",
        "Enabled: Mod Ring",
        "Enabled: Old Mod",
      ]),
    );
    expect(screen.getByRole("switch", { name: "Enabled: Formula Hybrid" })).toBeChecked();
    expect(screen.getByRole("switch", { name: "Enabled: Old Mod" })).not.toBeChecked();
    expect(within(list).getByText("Car · old_mod · Disabled")).toBeInTheDocument();
  });

  it("disables and enables a mod with the switch", async () => {
    const backend = mockBackend(withGame, data);
    renderApp("/mods");
    await userEvent.click(await screen.findByRole("switch", { name: "Enabled: Formula Hybrid" }));
    await waitFor(() => expect(screen.getByRole("switch", { name: "Enabled: Formula Hybrid" })).not.toBeChecked());
    expect(backend.state.disabled).toEqual([{ kind: "car", id: "rss_formula_hybrid", name: "Formula Hybrid" }]);
    await userEvent.click(screen.getByRole("switch", { name: "Enabled: Formula Hybrid" }));
    await waitFor(() => expect(screen.getByRole("switch", { name: "Enabled: Formula Hybrid" })).toBeChecked());
    expect(backend.state.disabled).toEqual([]);
  });

  it("shows a refused enable", async () => {
    mockBackend(withGame, {
      ...data,
      disabled: [{ kind: "car", id: "old_mod", name: "Old Mod" }],
      contentError: "old_mod is installed again; uninstall one of the copies first",
    });
    renderApp("/mods");
    await userEvent.click(await screen.findByRole("switch", { name: "Enabled: Old Mod" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("old_mod is installed again; uninstall one of the copies first");
  });

  it("uninstalls after confirmation", async () => {
    const backend = mockBackend(withGame, { cars: sampleCars, tracks: [...sampleTracks, modTrack] });
    renderApp("/mods");
    await userEvent.click(await screen.findByRole("button", { name: "Uninstall Mod Ring" }));
    const dialog = screen.getByRole("alertdialog", { name: "Uninstall Mod Ring?" });
    expect(dialog).toHaveAccessibleDescription("Mod Ring will be moved to the Recycle Bin.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(backend.state.deleted).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Uninstall Mod Ring" }));
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Uninstall" }));
    await waitFor(() => expect(backend.state.deleted).toEqual([{ kind: "track", id: "mod_ring", disabled: false }]));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Uninstall Mod Ring" })).not.toBeInTheDocument());
  });

  it("uninstalls a disabled item from the disabled folder", async () => {
    const backend = mockBackend(withGame, { ...data, disabled: [{ kind: "car", id: "old_mod", name: "Old Mod" }] });
    renderApp("/mods");
    await userEvent.click(await screen.findByRole("button", { name: "Uninstall Old Mod" }));
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Uninstall" }));
    await waitFor(() => expect(backend.state.deleted).toEqual([{ kind: "car", id: "old_mod", disabled: true }]));
  });

  it("blocks installed-list actions while a mod operation is busy", async () => {
    mockBackend(withGame, { ...data, modStatus: { ...IDLE_MOD, phase: "installing", done: 1, total: 5 } });
    renderApp("/mods");
    const sw = await screen.findByRole("switch", { name: "Enabled: Formula Hybrid" });
    await waitFor(() => expect(sw).toBeDisabled());
    expect(screen.getByRole("button", { name: "Uninstall Formula Hybrid" })).toBeDisabled();
  });

  it("blocks installed-list actions while the game is running", async () => {
    mockBackend(withGame, { ...data, gameStatus: { phase: "running", error: null, summary: null, logTail: [] } });
    renderApp("/mods");
    const sw = await screen.findByRole("switch", { name: "Enabled: Formula Hybrid" });
    await waitFor(() => expect(sw).toBeDisabled());
    expect(screen.getByRole("button", { name: "Uninstall Formula Hybrid" })).toBeDisabled();
    expect(screen.getByText("Close Assetto Corsa to change cars or tracks.")).toBeInTheDocument();
  });

  it("blocks installed-list actions during a CSP job", async () => {
    mockBackend(withGame, {
      ...data,
      cspJobStatus: { phase: "installing", version: "0.2.11", downloadedKb: 0, totalKb: 0, error: null },
    });
    renderApp("/mods");
    const sw = await screen.findByRole("switch", { name: "Enabled: Formula Hybrid" });
    await waitFor(() => expect(sw).toBeDisabled());
    expect(screen.getByRole("button", { name: "Uninstall Formula Hybrid" })).toBeDisabled();
    expect(screen.getByText("Wait for the Custom Shaders Patch operation to finish.")).toBeInTheDocument();
  });

  it("does not install a previewed mod while the game is running", async () => {
    mockBackend(withGame, {
      ...data,
      modStatus: readyModStatus,
      gameStatus: { phase: "starting", error: null, summary: null, logTail: [] },
    });
    renderApp("/mods");
    await userEvent.selectOptions(await screen.findByRole("combobox", { name: "Action for Blue Livery" }), "skip");
    const install = screen.getByRole("button", { name: "Install" });
    await waitFor(() => expect(install).toBeDisabled());
    // Once in the preview card and once above the installed list.
    expect(screen.getAllByText("Close Assetto Corsa to change cars or tracks.")).toHaveLength(2);
  });

  it("renders distinct rows when enabled and disabled copies share an id", async () => {
    const errorSpy = vi.spyOn(console, "error").mockImplementation(() => {});
    try {
      mockBackend(withGame, {
        ...data,
        disabled: [{ kind: "car", id: "rss_formula_hybrid", name: "Formula Hybrid (old)" }],
      });
      renderApp("/mods");
      const list = await screen.findByRole("list", { name: "Installed mods" });
      expect(within(list).getAllByRole("listitem")).toHaveLength(2);
      expect(screen.getByRole("switch", { name: "Enabled: Formula Hybrid" })).toBeChecked();
      expect(screen.getByRole("switch", { name: "Enabled: Formula Hybrid (old)" })).not.toBeChecked();
      expect(errorSpy).not.toHaveBeenCalled();
    } finally {
      errorSpy.mockRestore();
    }
  });

  it("is translated to Ukrainian", async () => {
    mockBackend({ ...withGame, language: "uk" }, data);
    renderApp("/mods");
    expect(await screen.findByRole("heading", { name: "Моди" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Встановлення модів" })).toBeInTheDocument();
  });
});
