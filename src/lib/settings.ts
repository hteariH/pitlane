import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, type Settings } from "./api";

export const settingsKey = ["settings"] as const;

export function useSettings() {
  return useQuery({ queryKey: settingsKey, queryFn: api.getSettings, staleTime: Infinity });
}

export function useSaveSettings() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: api.setSettings,
    onMutate: (next: Settings) => {
      queryClient.setQueryData(settingsKey, next);
    },
    onSettled: () => queryClient.invalidateQueries({ queryKey: settingsKey }),
  });
}
