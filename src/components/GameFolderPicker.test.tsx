import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { api } from "../lib/api";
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

  it("browses for a folder and shows a validation problem", async () => {
    vi.mocked(open).mockResolvedValue("E:\\Wrong");
    const backend = mockBackend({}, { rootCheck: { "E:\\Wrong": "missingAcs" } });
    renderPicker();
    await userEvent.click(await screen.findByRole("button", { name: "Browse…" }));
    await waitFor(() => expect(backend.state.settings.acRoot).toBe("E:\\Wrong"));
    expect(await screen.findByText("acs.exe was not found in this folder")).toBeInTheDocument();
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
