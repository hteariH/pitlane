import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { api } from "../lib/api";
import { CSP_INFO_KEY } from "../lib/csp";
import { settingsKey } from "../lib/settings";
import { mockBackend } from "../test/backend";
import { GameFolderPicker } from "./GameFolderPicker";

function renderPicker() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <GameFolderPicker />
    </QueryClientProvider>,
  );
}

describe("GameFolderPicker", () => {
  it("shows the saved folder and its status", async () => {
    mockBackend({ acRoot: "D:\\AC" });
    renderPicker();
    expect(await screen.findByText("D:\\AC")).toBeInTheDocument();
    expect(await screen.findByText("Assetto Corsa found")).toBeInTheDocument();
  });

  it("auto-detects, saves and starts a scan", async () => {
    const backend = mockBackend({}, { detectedRoot: "C:\\Steam\\steamapps\\common\\assettocorsa" });
    renderPicker();
    expect(await screen.findByText("Not set")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Detect automatically" }));
    await waitFor(() => expect(backend.state.settings.acRoot).toBe("C:\\Steam\\steamapps\\common\\assettocorsa"));
    await waitFor(() => expect(backend.state.scansStarted).toBe(1));
  });

  it("explains when detection finds nothing", async () => {
    mockBackend({}, { detectedRoot: null });
    renderPicker();
    await userEvent.click(await screen.findByRole("button", { name: "Detect automatically" }));
    expect(await screen.findByText(/was not found automatically/)).toBeInTheDocument();
  });

  it("browses for a folder, saves it and starts a scan", async () => {
    vi.mocked(open).mockResolvedValue("E:\\Good");
    const backend = mockBackend({});
    renderPicker();
    await userEvent.click(await screen.findByRole("button", { name: "Browse…" }));
    await waitFor(() => expect(backend.state.settings.acRoot).toBe("E:\\Good"));
    await waitFor(() => expect(backend.state.scansStarted).toBe(1));
  });

  it("refreshes the cached CSP status after switching folders", async () => {
    vi.mocked(open).mockResolvedValue("E:\\Good");
    const backend = mockBackend({ acRoot: "D:\\AC" });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    client.setQueryData(CSP_INFO_KEY, {
      installed: true,
      enabled: true,
      version: "0.2.9",
      build: 3000,
      disabledExternally: false,
      backups: [],
    });
    render(
      <QueryClientProvider client={client}>
        <GameFolderPicker />
      </QueryClientProvider>,
    );
    await userEvent.click(await screen.findByRole("button", { name: "Browse…" }));
    await waitFor(() => expect(backend.state.settings.acRoot).toBe("E:\\Good"));
    await waitFor(() => expect(client.getQueryState(CSP_INFO_KEY)?.isInvalidated).toBe(true));
  });

  it("does not save a folder that fails validation", async () => {
    vi.mocked(open).mockResolvedValue("E:\\Wrong");
    const backend = mockBackend({ acRoot: "D:\\AC" }, { rootCheck: { "E:\\Wrong": "missingAcs" } });
    renderPicker();
    await userEvent.click(await screen.findByRole("button", { name: "Browse…" }));
    expect(
      await screen.findByText("Folder not used: acs.exe was not found in this folder"),
    ).toBeInTheDocument();
    expect(backend.state.settings.acRoot).toBe("D:\\AC");
    expect(backend.state.scansStarted).toBe(0);
    expect(screen.getByText("D:\\AC")).toBeInTheDocument();
  });

  it("does not save an auto-detected folder that fails validation", async () => {
    const backend = mockBackend({}, { detectedRoot: "E:\\Broken", rootCheck: { "E:\\Broken": "missingContent" } });
    renderPicker();
    await userEvent.click(await screen.findByRole("button", { name: "Detect automatically" }));
    expect(await screen.findByText("Folder not used: The content folder was not found")).toBeInTheDocument();
    expect(backend.state.settings.acRoot).toBeNull();
  });

  it("opens only one folder dialog while one is pending", async () => {
    let resolve: (path: string | null) => void = () => {};
    vi.mocked(open).mockClear();
    vi.mocked(open).mockImplementationOnce(() => new Promise<string | null>((r) => (resolve = r)));
    mockBackend({});
    renderPicker();
    const browse = await screen.findByRole("button", { name: "Browse…" });
    await userEvent.click(browse);
    expect(browse).toBeDisabled();
    await userEvent.click(browse);
    expect(open).toHaveBeenCalledTimes(1);
    resolve(null);
    await waitFor(() => expect(browse).toBeEnabled());
  });

  it("keeps settings changed while the dialog was open", async () => {
    let resolve: (path: string | null) => void = () => {};
    vi.mocked(open).mockImplementationOnce(() => new Promise<string | null>((r) => (resolve = r)));
    const backend = mockBackend({});
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <GameFolderPicker />
      </QueryClientProvider>,
    );
    await userEvent.click(await screen.findByRole("button", { name: "Browse…" }));
    // Theme changed elsewhere (e.g. in the setup screen) while the OS dialog is open.
    client.setQueryData(settingsKey, { ...backend.state.settings, theme: "light" });
    resolve("E:\\Good");
    await waitFor(() => expect(backend.state.settings.acRoot).toBe("E:\\Good"));
    expect(backend.state.settings.theme).toBe("light");
  });

  it("shows an error when detection fails", async () => {
    mockBackend();
    vi.spyOn(api, "detectAcRoot").mockRejectedValueOnce(new Error("registry locked"));
    renderPicker();
    await userEvent.click(await screen.findByRole("button", { name: "Detect automatically" }));
    expect(await screen.findByText("Something went wrong: registry locked")).toBeInTheDocument();
  });

  it("shows an error when the folder dialog fails", async () => {
    vi.mocked(open).mockRejectedValueOnce(new Error("dialog unavailable"));
    const backend = mockBackend({ acRoot: "D:\\AC" });
    renderPicker();
    await userEvent.click(await screen.findByRole("button", { name: "Browse…" }));
    expect(await screen.findByText("Something went wrong: dialog unavailable")).toBeInTheDocument();
    expect(backend.state.settings.acRoot).toBe("D:\\AC");
  });
});
