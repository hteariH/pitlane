import { open, save } from "@tauri-apps/plugin-dialog";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "./api";
import { markScanRunning } from "./library";

export function useAppInfo() {
  return useQuery({ queryKey: ["appInfo"], queryFn: api.getAppInfo, staleTime: Infinity });
}

export function useExportUserData() {
  return useMutation({ mutationFn: (path: string) => api.exportUserData(path) });
}

export function useImportUserData() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (path: string) => api.importUserData(path),
    onSuccess: async () => {
      await queryClient.invalidateQueries();
      try {
        const started = await api.startScan();
        if (started) markScanRunning(queryClient);
      } catch {
        // Scanning is optional if imported settings have no valid game folder.
      }
    },
  });
}

export function useCheckForUpdates() {
  return useMutation({ mutationFn: api.checkForUpdates });
}

export async function chooseExportPath(filterName: string): Promise<string | null> {
  const picked = await save({
    defaultPath: "pitlane-backup.json",
    filters: [{ name: filterName, extensions: ["json"] }],
  });
  return picked || null;
}

export async function chooseImportPath(filterName: string): Promise<string | null> {
  const picked = await open({
    multiple: false,
    filters: [{ name: filterName, extensions: ["json"] }],
  });
  if (!picked) return null;
  return Array.isArray(picked) ? (picked[0] ?? null) : picked;
}
