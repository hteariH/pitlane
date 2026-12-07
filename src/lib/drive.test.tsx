import { act, renderHook, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";
import { mockBackend } from "../test/backend";
import { sampleCars, sampleTracks, sampleWeathers } from "../test/fixtures";
import { useApplyDriveSetup, useDriveEditor } from "./drive";

function setupHooks() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const wrapper = ({ children }: { children: ReactNode }) => <QueryClientProvider client={client}>{children}</QueryClientProvider>;
  return renderHook(() => ({ editor: useDriveEditor(), apply: useApplyDriveSetup() }), { wrapper });
}

describe("useDriveEditor", () => {
  it("reflects edits synchronously and resyncs after an external change", async () => {
    mockBackend({}, { cars: sampleCars, tracks: sampleTracks, weathers: sampleWeathers });
    const { result } = setupHooks();
    await waitFor(() => expect(result.current.editor.setup).toBeDefined());
    act(() => result.current.editor.update((s) => ({ ...s, durationMinutes: 42 })));
    expect(result.current.editor.setup?.durationMinutes).toBe(42);
    await act(async () => {
      await result.current.apply((s) => ({ ...s, durationMinutes: 99 }));
    });
    await waitFor(() => expect(result.current.editor.setup?.durationMinutes).toBe(99));
  });
});
