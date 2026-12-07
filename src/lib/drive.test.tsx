import { act, renderHook, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";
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

  it("flushes only the latest pending edit on unmount and cancels its timer", async () => {
    const { calls } = mockBackend();
    const writes = () => calls.filter(({ cmd }) => cmd === "set_drive_setup");
    const { result, unmount } = setupHooks();
    await waitFor(() => expect(result.current.editor.setup).toBeDefined());

    vi.useFakeTimers();
    try {
      act(() => {
        result.current.editor.update((s) => ({ ...s, durationMinutes: 42 }));
        result.current.editor.update((s) => ({ ...s, durationMinutes: 51 }));
      });
      const latest = result.current.editor.setup;
      expect(latest?.durationMinutes).toBe(51);
      expect(writes()).toHaveLength(0);

      unmount();
      expect(writes()).toEqual([{ cmd: "set_drive_setup", args: { setup: latest } }]);
      await vi.advanceTimersByTimeAsync(300);
      expect(writes()).toHaveLength(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it("does not write again on unmount after the debounce has saved", async () => {
    const { calls } = mockBackend();
    const writes = () => calls.filter(({ cmd }) => cmd === "set_drive_setup");
    const { result, unmount } = setupHooks();
    await waitFor(() => expect(result.current.editor.setup).toBeDefined());

    vi.useFakeTimers();
    try {
      act(() => result.current.editor.update((s) => ({ ...s, durationMinutes: 34 })));
      await vi.advanceTimersByTimeAsync(299);
      expect(writes()).toHaveLength(0);
      await vi.advanceTimersByTimeAsync(1);
      expect(writes()).toHaveLength(1);

      unmount();
      expect(writes()).toHaveLength(1);
    } finally {
      vi.useRealTimers();
    }
  });
});
