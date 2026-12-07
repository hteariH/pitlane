import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useRef } from "react";
import {
  api,
  type GameStatus,
  type JoinServerRequest,
  type OnlineStatus,
  type ServerQuery,
} from "./api";

export const ONLINE_STATUS_KEY = ["onlineStatus"] as const;
const PING_LIST_REFRESH_MS = 2000;

export const EMPTY_SERVER_QUERY: ServerQuery = {
  search: "",
  haveAllContent: false,
  noPassword: false,
  nonEmpty: false,
  favouritesOnly: false,
  country: null,
  sort: "players",
};

export const isOnlineBusy = (status?: OnlineStatus) => Boolean(status?.loading || status?.pinging);

export function useOnlineIdentity() {
  return useQuery({ queryKey: ["onlineIdentity"], queryFn: api.getOnlineIdentity, staleTime: 60_000 });
}

/** Polls while fetching the lobby or pinging servers, throttling list refreshes during pings. */
export function useOnlineStatus() {
  const queryClient = useQueryClient();
  const lastListRefresh = useRef(0);
  return useQuery({
    queryKey: ONLINE_STATUS_KEY,
    queryFn: async () => {
      const previous = queryClient.getQueryData<OnlineStatus>(ONLINE_STATUS_KEY);
      const next = await api.getOnlineStatus();
      const phaseChanged =
        previous !== undefined &&
        (previous.loading !== next.loading ||
          previous.pinging !== next.pinging ||
          previous.serversCount !== next.serversCount);
      const pingAdvanced = previous !== undefined && previous.pinged !== next.pinged;
      const now = Date.now();
      if (phaseChanged || (pingAdvanced && now - lastListRefresh.current >= PING_LIST_REFRESH_MS)) {
        lastListRefresh.current = now;
        await queryClient.invalidateQueries({ queryKey: ["onlineServers"] });
      }
      return next;
    },
    refetchInterval: (query) => (isOnlineBusy(query.state.data) ? 600 : false),
  });
}

export function useRefreshServers() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: api.refreshServers,
    onSuccess: async (started) => {
      if (started) {
        queryClient.setQueryData<OnlineStatus>(ONLINE_STATUS_KEY, (prev) => ({
          loading: true,
          pinging: false,
          pinged: 0,
          total: prev?.total ?? 0,
          stale: prev?.stale ?? false,
          error: null,
          fetchedAt: prev?.fetchedAt ?? null,
          serversCount: prev?.serversCount ?? 0,
        }));
      }
      await queryClient.invalidateQueries({ queryKey: ONLINE_STATUS_KEY });
    },
  });
}

export function useServers(query: ServerQuery, enabled = true) {
  return useQuery({
    queryKey: ["onlineServers", query],
    queryFn: () => api.listServers(query),
    enabled,
    placeholderData: keepPreviousData,
  });
}

export function useServerDetails(ip: string | null, httpPort: number | null) {
  return useQuery({
    queryKey: ["serverDetails", ip, httpPort],
    queryFn: () => api.getServerDetails(ip!, httpPort!),
    enabled: Boolean(ip && httpPort),
  });
}

export function useAddServer() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (address: string) => api.addServer(address),
    onSuccess: async () => {
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: ["onlineServers"] }),
        queryClient.invalidateQueries({ queryKey: ONLINE_STATUS_KEY }),
      ]);
    },
  });
}

export function useRemoveManualServer() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => api.removeManualServer(id),
    onSuccess: async () => {
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: ["onlineServers"] }),
        queryClient.invalidateQueries({ queryKey: ["serverDetails"] }),
        queryClient.invalidateQueries({ queryKey: ONLINE_STATUS_KEY }),
      ]);
    },
  });
}

export function useSetServerFavourite() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (v: { ip: string; httpPort: number; name: string; on: boolean }) =>
      api.setServerFavourite(v.ip, v.httpPort, v.name, v.on),
    onSuccess: async (_data, v) => {
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: ["onlineServers"] }),
        queryClient.invalidateQueries({ queryKey: ["serverDetails", v.ip, v.httpPort] }),
      ]);
    },
  });
}

export function useJoinServer() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (request: JoinServerRequest) => api.joinServer(request),
    onSuccess: async () => {
      queryClient.setQueryData<GameStatus>(["gameStatus"], {
        phase: "starting",
        error: null,
        summary: null,
        logTail: [],
      });
      await queryClient.invalidateQueries({ queryKey: ["gameStatus"] });
    },
  });
}

export function formatDurationSeconds(seconds: number): string {
  const mins = Math.floor(seconds / 60);
  const secs = seconds % 60;
  if (mins >= 60) {
    const hrs = Math.floor(mins / 60);
    const rem = mins % 60;
    return `${hrs}h ${String(rem).padStart(2, "0")}m`;
  }
  return secs > 0 ? `${mins}:${String(secs).padStart(2, "0")}` : `${mins}m`;
}
