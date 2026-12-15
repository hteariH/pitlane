import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { mockBackend } from "../test/backend";
import { GameFolderSetup } from "./GameFolderSetup";
import { SetupChecks } from "./SetupChecks";

function renderChecks(ui = <SetupChecks />) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(<QueryClientProvider client={client}>{ui}</QueryClientProvider>);
}

const row = async (id: string) => within(await screen.findByTestId(`env-${id}`));

describe("SetupChecks", () => {
  it("shows everything as fine on a complete install", async () => {
    mockBackend(
      { acRoot: "D:\\AC" },
      {
        env: { steam: true, vcRedist: true },
        cspInfo: { installed: true, enabled: true, version: "0.2.9", build: 3000, disabledExternally: false, backups: [] },
        scan: { running: false, done: 10, total: 10, cars: 8, tracks: 2, error: null },
      },
    );
    renderChecks();
    expect(await (await row("steam")).findByText("Steam is installed")).toBeInTheDocument();
    expect(await (await row("vcRedist")).findByText("Visual C++ 2015–2022 (x86) is installed")).toBeInTheDocument();
    expect(await (await row("csp")).findByText("Installed (0.2.9)")).toBeInTheDocument();
    expect(await (await row("index")).findByText("8 cars and 2 tracks indexed")).toBeInTheDocument();
    for (const id of ["steam", "vcRedist", "csp", "index"]) {
      expect(screen.getByTestId(`env-${id}`)).toHaveAttribute("data-tone", "ok");
    }
  });

  it("warns, without blocking, about a missing Steam, runtime and CSP", async () => {
    mockBackend({ acRoot: "D:\\AC" }, { env: { steam: false, vcRedist: false } });
    renderChecks();
    expect(await (await row("steam")).findByText(/Steam was not found/)).toBeInTheDocument();
    expect(await (await row("vcRedist")).findByText(/Visual C\+\+ 2015–2022 \(x86\) was not found/)).toBeInTheDocument();
    expect(await (await row("csp")).findByText(/Not installed\. It is optional/)).toBeInTheDocument();
    for (const id of ["steam", "vcRedist", "csp"]) {
      expect(screen.getByTestId(`env-${id}`)).toHaveAttribute("data-tone", "warn");
    }
  });

  it("flags a Custom Shaders Patch that is installed but turned off", async () => {
    mockBackend(
      { acRoot: "D:\\AC" },
      { cspInfo: { installed: true, enabled: false, version: "0.2.9", build: 3000, disabledExternally: false, backups: [] } },
    );
    renderChecks();
    expect(await (await row("csp")).findByText("Installed but turned off")).toBeInTheDocument();
    expect(screen.getByTestId("env-csp")).toHaveAttribute("data-tone", "warn");
  });

  it("shows the initial indexing progress while the library scan runs", async () => {
    mockBackend(
      { acRoot: "D:\\AC" },
      { scan: { running: true, done: 3, total: 12, cars: 0, tracks: 0, error: null } },
    );
    renderChecks();
    expect(await (await row("index")).findByText("Indexing content… 3 / 12")).toBeInTheDocument();
    expect(screen.getByTestId("env-index")).toHaveAttribute("data-tone", "pending");
  });

  it("reports a failed scan instead of spinning forever", async () => {
    mockBackend(
      { acRoot: "D:\\AC" },
      { scan: { running: false, done: 0, total: 0, cars: 0, tracks: 0, error: "disk unplugged" } },
    );
    renderChecks();
    expect(await (await row("index")).findByText("Indexing failed: disk unplugged")).toBeInTheDocument();
    expect(screen.getByTestId("env-index")).toHaveAttribute("data-tone", "warn");
  });

  it("reports a failing environment check rather than a false verdict", async () => {
    mockBackend({ acRoot: "D:\\AC" }, { envError: "registry unavailable" });
    renderChecks();
    expect(await (await row("steam")).findByText(/Could not run the check: .*registry unavailable/)).toBeInTheDocument();
    expect(screen.getByTestId("env-vcRedist")).toHaveAttribute("data-tone", "warn");
  });
});

describe("GameFolderSetup environment panel", () => {
  it("is shown only once the game folder is valid", async () => {
    mockBackend({ acRoot: "E:\\Wrong", onboardingCompleted: false }, { rootCheck: { "E:\\Wrong": "missingAcs" } });
    renderChecks(<GameFolderSetup />);
    expect(await screen.findByText("acs.exe was not found in this folder")).toBeInTheDocument();
    expect(screen.queryByText("Environment check")).not.toBeInTheDocument();
  });

  it("is shown for a valid folder and never disables Continue", async () => {
    mockBackend(
      { acRoot: "D:\\AC", onboardingCompleted: false },
      { env: { steam: false, vcRedist: false } },
    );
    renderChecks(<GameFolderSetup />);
    expect(await screen.findByText("Environment check")).toBeInTheDocument();
    expect(await (await row("steam")).findByText(/Steam was not found/)).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: /Continue/ })).toBeEnabled();
  });
});
