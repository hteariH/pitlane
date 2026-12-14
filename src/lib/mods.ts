import { open } from "@tauri-apps/plugin-dialog";
import { useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { api, type ContentKind, type InstallChoice, type ModStatus } from "./api";
import { isCspJobBusy, useCspJobStatus } from "./csp";
import { isBusy as isGameBusy, useGameStatus } from "./drive";
import { markScanRunning } from "./library";

export const MOD_STATUS_KEY = ["modStatus"] as const;
export const IDLE_MOD_STATUS: ModStatus = { phase: "idle", done: 0, total: 0, preview: null, result: null, error: null };
export const ARCHIVE_EXTENSIONS = ["zip", "7z", "rar"];

export const isModBusy = (status?: ModStatus) => status?.phase === "unpacking" || status?.phase === "installing";

/**
 * Why car / track files must not be changed right now: the game (it keeps `.kn5` / `data.acd` open) or a
 * Custom Shaders Patch job is running. The backend refuses these changes too; this only keeps the buttons honest.
 */
export function useContentLock(): "game" | "csp" | null {
  const game = useGameStatus();
  const cspJob = useCspJobStatus();
  if (isGameBusy(game.data)) return "game";
  if (isCspJobBusy(cspJob.data)) return "csp";
  return null;
}

/** Polls while unpacking or installing; after an install it follows the rescan the backend started. */
export function useModStatus() {
  const queryClient = useQueryClient();
  return useQuery({
    queryKey: MOD_STATUS_KEY,
    queryFn: async () => {
      const previous = queryClient.getQueryData<ModStatus>(MOD_STATUS_KEY);
      const next = await api.getModStatus();
      if (previous?.phase === "installing" && next.phase !== "installing") {
        markScanRunning(queryClient);
        await queryClient.invalidateQueries({ queryKey: ["scanStatus"] });
      }
      return next;
    },
    refetchInterval: (query) => (isModBusy(query.state.data) ? 500 : false),
  });
}

/** Starts unpacking and detection in the background (usable outside React, e.g. from the palette). */
export async function analyzeSources(queryClient: QueryClient, paths: string[]) {
  await api.analyzeMods(paths);
  queryClient.setQueryData<ModStatus>(MOD_STATUS_KEY, { ...IDLE_MOD_STATUS, phase: "unpacking" });
  await queryClient.invalidateQueries({ queryKey: MOD_STATUS_KEY });
}

export function useAnalyzeMods() {
  const queryClient = useQueryClient();
  return useMutation({ mutationFn: (paths: string[]) => analyzeSources(queryClient, paths) });
}

/** System picker for archives or folders; null when cancelled. */
export async function chooseSources(kind: "archive" | "folder", filterName: string): Promise<string[] | null> {
  const picked =
    kind === "archive"
      ? await open({ multiple: true, filters: [{ name: filterName, extensions: ARCHIVE_EXTENSIONS }] })
      : await open({ directory: true, multiple: true });
  if (!picked) return null;
  const list = Array.isArray(picked) ? picked : [picked];
  return list.length > 0 ? list : null;
}

export function useInstallMods() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (v: { job: number; choices: InstallChoice[] }) => api.installMods(v.job, v.choices),
    onSuccess: async () => {
      queryClient.setQueryData<ModStatus>(MOD_STATUS_KEY, { ...IDLE_MOD_STATUS, phase: "installing" });
      await queryClient.invalidateQueries({ queryKey: MOD_STATUS_KEY });
    },
  });
}

export function useDiscardMods() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: api.discardMods,
    onSettled: () => queryClient.invalidateQueries({ queryKey: MOD_STATUS_KEY }),
  });
}

export function useDisabledContent() {
  return useQuery({ queryKey: ["disabledContent"], queryFn: api.listDisabled });
}

/** Disable / enable / delete; the backend rescans afterwards. */
function useContentChange<V>(change: (v: V) => Promise<void>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: change,
    onSuccess: async () => {
      markScanRunning(queryClient);
      await Promise.all(
        ["scanStatus", "disabledContent"].map((k) => queryClient.invalidateQueries({ queryKey: [k] })),
      );
    },
  });
}

export function useSetContentEnabled() {
  return useContentChange((v: { kind: ContentKind; id: string; enabled: boolean }) =>
    api.setContentEnabled(v.kind, v.id, v.enabled),
  );
}

export function useDeleteContent() {
  return useContentChange((v: { kind: ContentKind; id: string; disabled: boolean }) =>
    api.deleteContent(v.kind, v.id, v.disabled),
  );
}
