import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { api } from "../lib/api";
import { settingsKey } from "../lib/settings";
import { mockBackend } from "../test/backend";
import { GameFolderSetup } from "./GameFolderSetup";

function renderSetup() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <GameFolderSetup />
    </QueryClientProvider>,
  );
}

describe("GameFolderSetup", () => {
  it("cannot continue without a valid game folder", async () => {
    mockBackend({});
    renderSetup();
    expect(await screen.findByRole("button", { name: /Continue/ })).toBeDisabled();
  });

  it("cannot continue while the saved folder fails validation", async () => {
    mockBackend({ acRoot: "E:\\Wrong", onboardingCompleted: false }, { rootCheck: { "E:\\Wrong": "missingAcs" } });
    renderSetup();
    expect(await screen.findByText("acs.exe was not found in this folder")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Continue/ })).toBeDisabled();
  });

  it("confirms an auto-detected folder before onboarding completes", async () => {
    const backend = mockBackend({ acRoot: "D:\\AC", onboardingCompleted: false });
    renderSetup();
    const next = await screen.findByRole("button", { name: /Continue/ });
    await waitFor(() => expect(next).toBeEnabled());
    expect(backend.state.settings.onboardingCompleted).toBe(false);
    await userEvent.click(next);
    await waitFor(() => expect(backend.state.settings.onboardingCompleted).toBe(true));
    expect(backend.state.settings.acRoot).toBe("D:\\AC");
  });

  it("disables Continue while the confirmation is being saved", async () => {
    mockBackend({ acRoot: "D:\\AC", onboardingCompleted: false });
    let release: () => void = () => {};
    const setSettings = vi.spyOn(api, "setSettings").mockImplementation(
      () => new Promise<void>((r) => (release = r)),
    );
    renderSetup();
    const next = await screen.findByRole("button", { name: /Continue/ });
    await waitFor(() => expect(next).toBeEnabled());
    await userEvent.click(next);
    expect(next).toBeDisabled();
    await userEvent.click(next);
    expect(setSettings).toHaveBeenCalledTimes(1);
    release();
    await waitFor(() => expect(next).toBeEnabled());
    setSettings.mockRestore();
  });

  it("keeps a folder saved elsewhere when the theme changes", async () => {
    const backend = mockBackend({ acRoot: "D:\\AC", onboardingCompleted: false });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <GameFolderSetup />
      </QueryClientProvider>,
    );
    const theme = await screen.findByRole("combobox", { name: "Theme" });
    // The picker saved a new folder; this render may still hold the old snapshot.
    client.setQueryData(settingsKey, { ...backend.state.settings, acRoot: "E:\\New" });
    await userEvent.selectOptions(theme, "light");
    await waitFor(() => expect(backend.state.settings.theme).toBe("light"));
    expect(backend.state.settings.acRoot).toBe("E:\\New");
  });
});
