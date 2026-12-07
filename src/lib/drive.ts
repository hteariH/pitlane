import { error as logError } from "@tauri-apps/plugin-log";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, type DriveSetup, type GameStatus } from "./api";

export const DRIVE_KEY = ["driveSetup"] as const;
const SAVE_DELAY_MS = 300;

export const isBusy = (status?: GameStatus) => status?.phase === "starting" || status?.phase === "running";

export function useDriveSetup() {
  return useQuery({ queryKey: DRIVE_KEY, queryFn: api.getDriveSetup, staleTime: Infinity });
}

function save(setup: DriveSetup) {
  return api.setDriveSetup(setup).catch((e: unknown) => {
    void logError(`saving the drive setup failed: ${String(e)}`);
  });
}

/**
 * Local edits: a synchronous local mirror keeps controlled inputs from reverting for a tick (query observers
 * are notified on a later macrotask), the cache is written at once, and the backend gets the latest value after a short pause.
 */
export function useDriveEditor() {
  const queryClient = useQueryClient();
  const { data } = useDriveSetup();
  const [local, setLocal] = useState<DriveSetup | undefined>(undefined);
  const lastWritten = useRef<DriveSetup | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const flush = useCallback(() => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
    const latest = queryClient.getQueryData<DriveSetup>(DRIVE_KEY);
    if (latest) void save(latest);
  }, [queryClient]);

  const update = useCallback(
    (change: (s: DriveSetup) => DriveSetup) => {
      const current = queryClient.getQueryData<DriveSetup>(DRIVE_KEY);
      if (!current) return;
      const next = change(current);
      lastWritten.current = next;
      queryClient.setQueryData(DRIVE_KEY, next);
      setLocal(next);
      if (timer.current) clearTimeout(timer.current);
      timer.current = setTimeout(flush, SAVE_DELAY_MS);
    },
    [queryClient, flush],
  );

  useEffect(
    () => () => {
      if (timer.current) flush();
    },
    [flush],
  );

  // Data that this hook did not write (recent setups, palette, first load) wins over the mirror.
  const setup = data !== undefined && data !== lastWritten.current ? data : (local ?? data);
  return { setup, update };
}

/** Immediate change from outside the Drive page (palette, recent setups). */
export function useApplyDriveSetup() {
  const queryClient = useQueryClient();
  return useCallback(
    async (change: (s: DriveSetup) => DriveSetup) => {
      const current = queryClient.getQueryData<DriveSetup>(DRIVE_KEY) ?? (await api.getDriveSetup());
      const next = change(current);
      queryClient.setQueryData(DRIVE_KEY, next);
      await save(next);
    },
    [queryClient],
  );
}

export function useWeathers() {
  return useQuery({ queryKey: ["weathers"], queryFn: api.listWeathers });
}

export function useRecentSetups(limit = 5) {
  return useQuery({ queryKey: ["recentSetups", limit], queryFn: () => api.recentSetups(limit) });
}

export function useGameStatus() {
  const queryClient = useQueryClient();
  return useQuery({
    queryKey: ["gameStatus"],
    queryFn: async () => {
      const previous = queryClient.getQueryData<GameStatus>(["gameStatus"]);
      const next = await api.getGameStatus();
      if (isBusy(previous) && !isBusy(next)) {
        await queryClient.invalidateQueries({ queryKey: ["recentSetups"] });
      }
      return next;
    },
    refetchInterval: (query) => (isBusy(query.state.data) ? 1000 : false),
  });
}

export function useLaunchGame() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (setup: DriveSetup) => api.launchGame(setup),
    onSuccess: async () => {
      queryClient.setQueryData<GameStatus>(["gameStatus"], { phase: "starting", error: null, summary: null, logTail: [] });
      await queryClient.invalidateQueries({ queryKey: ["gameStatus"] });
    },
  });
}

export function useClearGameStatus() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: api.clearGameStatus,
    onSettled: () => queryClient.invalidateQueries({ queryKey: ["gameStatus"] }),
  });
}
