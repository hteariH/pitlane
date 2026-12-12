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

/**
 * Saves a partial change on top of the *latest* cached settings, not the snapshot a component
 * rendered with, so a slow dialog or request cannot overwrite changes made in the meantime.
 */
export function useUpdateSettings() {
  const queryClient = useQueryClient();
  const { mutateAsync } = useSaveSettings();
  return async (patch: Partial<Settings>) => {
    const latest = queryClient.getQueryData<Settings>(settingsKey) ?? (await api.getSettings());
    await mutateAsync({ ...latest, ...patch });
  };
}

/** First-run setup is shown until a valid game folder is set and the user has confirmed it. */
export function needsSetup(settings: Settings): boolean {
  return !settings.acRoot || !settings.onboardingCompleted;
}
