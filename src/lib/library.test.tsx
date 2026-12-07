import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";
import { api } from "./api";
import { sampleCars } from "../test/fixtures";
import { mockBackend } from "../test/backend";
import { EMPTY_QUERY, useCars, useScanStatus, useStartScan } from "./library";

const done = { running: false, done: 3, total: 3, cars: 3, tracks: 0, error: null };

function wrapper() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  );
}

const listCarsCalls = (calls: { cmd: string }[]) => calls.filter((c) => c.cmd === "list_cars").length;

describe("scan refresh", () => {
  it("refetches cars after a rescan that finished before the next status fetch", async () => {
    const backend = mockBackend({ acRoot: "D:\AC" }, { cars: sampleCars, scan: { ...done, cars: 0 } });
    const { result } = renderHook(
      () => ({ cars: useCars(EMPTY_QUERY), status: useScanStatus(), start: useStartScan() }),
      { wrapper: wrapper() },
    );
    await waitFor(() => expect(result.current.cars.data).toHaveLength(3));
    await waitFor(() => expect(result.current.status.data).toBeDefined());
    const before = listCarsCalls(backend.calls);

    result.current.start.mutate();
    await waitFor(() => expect(backend.state.scansStarted).toBe(1));
    await waitFor(() => expect(listCarsCalls(backend.calls)).toBeGreaterThan(before));
  });

  it("refreshes index queries when the first status fetch is already idle with counts", async () => {
    const backend = mockBackend({ acRoot: "D:\AC" }, { cars: sampleCars, scan: done });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: Infinity } } });
    // Cars were fetched earlier (e.g. while the startup scan was still running).
    await client.fetchQuery({ queryKey: ["cars", EMPTY_QUERY], queryFn: () => api.listCars(EMPTY_QUERY) });
    const before = listCarsCalls(backend.calls);
    const { result } = renderHook(() => useScanStatus(), {
      wrapper: ({ children }: { children: ReactNode }) => (
        <QueryClientProvider client={client}>{children}</QueryClientProvider>
      ),
    });
    await waitFor(() => expect(result.current.data).toEqual(done));
    expect(client.getQueryState(["cars", EMPTY_QUERY])?.isInvalidated).toBe(true);
    expect(listCarsCalls(backend.calls)).toBe(before);
  });
});
