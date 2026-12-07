import { open } from "@tauri-apps/plugin-dialog";
import { useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { api, type CspInfo, type CspJobStatus } from "./api";

export const CSP_INFO_KEY = ["cspInfo"] as const;
export const CSP_JOB_KEY = ["cspJobStatus"] as const;
export const CSP_RELEASES_KEY = ["cspReleases"] as const;
export const CSP_DOWNLOAD_URL = "https://acstuff.club/patch/";

export const IDLE_CSP_JOB: CspJobStatus = {
  phase: "idle",
  version: null,
  downloadedKb: 0,
  totalKb: 0,
  error: null,
};

export const isCspJobBusy = (status?: CspJobStatus) =>
  status?.phase === "downloading" || status?.phase === "installing";

export function formatMegabytes(kb: number): string {
  return (kb / 1024).toFixed(1);
}

export function useCspInfo() {
  return useQuery({ queryKey: CSP_INFO_KEY, queryFn: api.getCspInfo });
}

export function useCspReleases() {
  return useQuery({
    queryKey: CSP_RELEASES_KEY,
    queryFn: api.listCspReleases,
    staleTime: 5 * 60_000,
    retry: false,
  });
}

async function invalidateCspDependents(queryClient: QueryClient) {
  await Promise.all([
    queryClient.invalidateQueries({ queryKey: CSP_INFO_KEY }),
    queryClient.invalidateQueries({ queryKey: ["onlineServers"] }),
    queryClient.invalidateQueries({ queryKey: ["serverDetails"] }),
  ]);
}

async function applyCspUpdate(queryClient: QueryClient, info: CspInfo) {
  queryClient.setQueryData<CspInfo>(CSP_INFO_KEY, info);
  await Promise.all([
    queryClient.invalidateQueries({ queryKey: CSP_JOB_KEY }),
    queryClient.invalidateQueries({ queryKey: ["onlineServers"] }),
    queryClient.invalidateQueries({ queryKey: ["serverDetails"] }),
  ]);
}

/** Polls while downloading or installing CSP and refreshes CSP + Online queries upon completion. */
export function useCspJobStatus() {
  const queryClient = useQueryClient();
  return useQuery({
    queryKey: CSP_JOB_KEY,
    queryFn: async () => {
      const previous = queryClient.getQueryData<CspJobStatus>(CSP_JOB_KEY);
      const next = await api.getCspJobStatus();
      const diskMayHaveChanged =
        next.phase === "done" || (previous?.phase === "installing" && next.phase === "failed");
      if (isCspJobBusy(previous) && diskMayHaveChanged) {
        await invalidateCspDependents(queryClient);
      }
      return next;
    },
    refetchInterval: (query) => (isCspJobBusy(query.state.data) ? 400 : false),
  });
}

export function useDownloadCsp() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (version: string) => api.downloadAndInstallCsp(version),
    onSuccess: async (_data, version) => {
      queryClient.setQueryData<CspJobStatus>(CSP_JOB_KEY, {
        phase: "downloading",
        version,
        downloadedKb: 0,
        totalKb: 0,
        error: null,
      });
      await queryClient.invalidateQueries({ queryKey: CSP_JOB_KEY });
    },
  });
}

export function useCancelCspDownload() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: api.cancelCspDownload,
    onSettled: () => queryClient.invalidateQueries({ queryKey: CSP_JOB_KEY }),
  });
}

export function useClearCspJobStatus() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: api.clearCspJobStatus,
    onSettled: () => queryClient.invalidateQueries({ queryKey: CSP_JOB_KEY }),
  });
}

export function useInstallCsp() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (archivePath: string) => api.installCsp(archivePath),
    onSuccess: (info) => applyCspUpdate(queryClient, info),
  });
}

export function useSetCspEnabled() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (enabled: boolean) => api.setCspEnabled(enabled),
    onSuccess: (info) => applyCspUpdate(queryClient, info),
  });
}

export function useRollbackCsp() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (backupId: string) => api.rollbackCsp(backupId),
    onSuccess: (info) => applyCspUpdate(queryClient, info),
  });
}

/** System picker for a single CSP .zip archive; null when cancelled. */
export async function chooseCspArchive(filterName: string): Promise<string | null> {
  const picked = await open({
    multiple: false,
    filters: [{ name: filterName, extensions: ["zip"] }],
  });
  if (!picked) return null;
  return Array.isArray(picked) ? (picked[0] ?? null) : picked;
}
