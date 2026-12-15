import { keepPreviousData, useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { api, type ContentKind, type LibraryQuery, type ScanStatus } from "./api";

export const EMPTY_QUERY: LibraryQuery = {
  search: "",
  brand: null,
  class: null,
  country: null,
  tag: null,
  origin: null,
  favouritesOnly: false,
  userTag: null,
};

export const trackKey = (id: string, layout: string) => (layout ? `${id}/${layout}` : id);

export function parseTrackKey(key: string): { id: string; layout: string } {
  const slash = key.indexOf("/");
  return slash < 0 ? { id: key, layout: "" } : { id: key.slice(0, slash), layout: key.slice(slash + 1) };
}

export function useCars(q: LibraryQuery, enabled = true) {
  return useQuery({ queryKey: ["cars", q], queryFn: () => api.listCars(q), placeholderData: keepPreviousData, enabled });
}

export function useTracks(q: LibraryQuery, enabled = true) {
  return useQuery({ queryKey: ["tracks", q], queryFn: () => api.listTracks(q), placeholderData: keepPreviousData, enabled });
}

export function useCar(id: string | null) {
  return useQuery({ queryKey: ["car", id], queryFn: () => api.getCar(id!), enabled: id !== null });
}

export function useTrack(id: string | null, layout: string) {
  return useQuery({ queryKey: ["track", id, layout], queryFn: () => api.getTrack(id!, layout), enabled: id !== null });
}

export function useFacets(kind: ContentKind) {
  return useQuery({ queryKey: ["facets", kind], queryFn: () => api.libraryFacets(kind) });
}

export function useAcRootCheck(path: string | null) {
  return useQuery({ queryKey: ["acRootCheck", path], queryFn: () => api.checkAcRoot(path!), enabled: path !== null });
}

/**
 * Steam / Visual C++ runtime check shown during first-run setup. It is a cheap probe, so it re-runs when the
 * window regains focus: a user who installs a missing runtime and switches back sees the row update.
 */
export function useEnvCheck() {
  return useQuery({ queryKey: ["envCheck"], queryFn: api.checkEnvironment, retry: false });
}

export function useSetFavourite() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (v: { kind: ContentKind; id: string; on: boolean }) => api.setFavourite(v.kind, v.id, v.on),
    onSettled: () =>
      Promise.all(
        ["cars", "tracks", "car", "track"].map((k) => queryClient.invalidateQueries({ queryKey: [k] })),
      ),
  });
}

export function useUserTags(kind: ContentKind, id: string) {
  return useQuery({ queryKey: ["userTags", kind, id], queryFn: () => api.getUserTags(kind, id) });
}

export function useSetUserTag() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (v: { kind: ContentKind; id: string; tag: string; on: boolean }) => api.setUserTag(v.kind, v.id, v.tag, v.on),
    onSettled: () =>
      Promise.all(["userTags", "facets", "cars", "tracks"].map((k) => queryClient.invalidateQueries({ queryKey: [k] }))),
  });
}

/** Data that depends on the game folder's content; refreshed when a scan finishes. */
const INDEX_KEYS = ["cars", "tracks", "car", "track", "facets", "weathers", "disabledContent", "cspInfo"];

export function useScanStatus() {
  const queryClient = useQueryClient();
  return useQuery({
    queryKey: ["scanStatus"],
    queryFn: async () => {
      const previous = queryClient.getQueryData<Awaited<ReturnType<typeof api.getScanStatus>>>(["scanStatus"]);
      const next = await api.getScanStatus();
      const finishedBeforeFirstPoll = !previous && !next.running && next.cars + next.tracks > 0;
      if ((previous?.running && !next.running) || finishedBeforeFirstPoll) {
        await Promise.all(INDEX_KEYS.map((k) => queryClient.invalidateQueries({ queryKey: [k] })));
      }
      return next;
    },
    refetchInterval: (query) => (query.state.data?.running ? 500 : false),
  });
}

/**
 * Marks a scan the backend just started as running, so the next status fetch observes running -> idle
 * (and refreshes the library) even when a small library finishes before that fetch.
 */
export function markScanRunning(queryClient: QueryClient) {
  queryClient.setQueryData<ScanStatus>(["scanStatus"], (prev) => ({
    done: 0,
    total: 0,
    cars: 0,
    tracks: 0,
    error: null,
    ...prev,
    running: true,
  }));
}

export function useStartScan() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: api.startScan,
    onSuccess: (started) => {
      if (started) markScanRunning(queryClient);
    },
    onSettled: () => queryClient.invalidateQueries({ queryKey: ["scanStatus"] }),
  });
}
