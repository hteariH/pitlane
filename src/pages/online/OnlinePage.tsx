import { useNavigate } from "@tanstack/react-router";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { GameFolderSetup } from "../../components/GameFolderSetup";
import type { ServerQuery, ServerSummary } from "../../lib/api";
import {
  EMPTY_SERVER_QUERY,
  isOnlineBusy,
  useAddServer,
  useOnlineStatus,
  useRefreshServers,
  useServers,
  useSetServerFavourite,
} from "../../lib/online";
import { needsSetup, useSettings } from "../../lib/settings";
import { AddServerDialog } from "./AddServerDialog";
import { OnlineToolbar } from "./OnlineToolbar";
import { ServerDetailsPane } from "./ServerDetailsPane";
import { ServerTable } from "./ServerTable";

export function OnlinePage({ initialServerId }: { initialServerId?: string }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { data: settings } = useSettings();
  const [query, setQuery] = useState<ServerQuery>(EMPTY_SERVER_QUERY);
  const [selectedId, setSelectedId] = useState<string | null>(initialServerId ?? null);
  const [selectedFallback, setSelectedFallback] = useState<ServerSummary | null>(null);
  const [addOpen, setAddOpen] = useState(false);

  const hasGame = settings ? !needsSetup(settings) : false;
  const status = useOnlineStatus();
  const page = useServers(query, hasGame);
  const refresh = useRefreshServers();
  const addServer = useAddServer();
  const setFav = useSetServerFavourite();
  const autoRefreshed = useRef(false);
  const triggerRefresh = refresh.mutate;

  useEffect(() => {
    if (!initialServerId) return;
    setQuery(EMPTY_SERVER_QUERY);
    setSelectedId(initialServerId);
    setSelectedFallback(null);
    void navigate({ to: "/online", search: { server: undefined }, replace: true });
  }, [initialServerId, navigate]);

  useEffect(() => {
    if (!hasGame || autoRefreshed.current || !status.data) return;
    autoRefreshed.current = true;
    if (status.data.serversCount === 0 && !isOnlineBusy(status.data)) {
      triggerRefresh();
    }
  }, [hasGame, status.data, triggerRefresh]);

  if (!settings) return null;
  if (needsSetup(settings)) return <GameFolderSetup />;

  const servers = page.data?.servers ?? [];
  const selectedServer: ServerSummary | undefined =
    servers.find((s) => s.id === selectedId) ??
    (selectedFallback && selectedFallback.id === selectedId ? selectedFallback : undefined);
  const busy = isOnlineBusy(status.data) || refresh.isPending;
  const actionError = refresh.error ?? setFav.error;

  return (
    <section className="-m-6 flex h-[calc(100%+3rem)] min-h-0">
      <div className="flex min-w-0 flex-1 flex-col">
        <div className="flex items-center justify-between border-b border-line px-4 py-3">
          <h1 className="text-lg font-semibold">{t("nav.online")}</h1>
          <span className="text-xs text-muted">
            {t("online.count", {
              shown: servers.length,
              total: page.data?.totalUnfiltered ?? servers.length,
            })}
          </span>
        </div>

        {(status.data?.stale || status.data?.error) && (
          <div
            role="status"
            className="flex flex-wrap items-center justify-between gap-2 border-b border-line bg-panel px-4 py-2 text-xs text-muted"
          >
            <span>
              {status.data.stale
                ? t("online.staleBanner", { detail: status.data.error ?? "" })
                : t("online.lobbyError", { detail: status.data.error ?? "" })}
            </span>
          </div>
        )}

        {actionError && (
          <p role="alert" className="border-b border-line bg-panel px-4 py-2 text-xs text-accent">
            {actionError.message}
          </p>
        )}

        <OnlineToolbar
          query={query}
          countries={page.data?.countries ?? []}
          busy={busy}
          onChange={setQuery}
          onRefresh={() => refresh.mutate()}
          onOpenAdd={() => {
            addServer.reset();
            setAddOpen(true);
          }}
        />

        <div className="min-h-0 flex-1 overflow-auto">
          <ServerTable
            servers={servers}
            selectedId={selectedId}
            loading={Boolean(status.data?.loading)}
            onSelect={(s) => {
              setSelectedId(s.id);
              setSelectedFallback(s);
            }}
            onToggleFavourite={(s) =>
              setFav.mutate({ ip: s.ip, httpPort: s.httpPort, name: s.name, on: !s.favourite })
            }
          />
        </div>
      </div>

      <aside className="w-[26rem] shrink-0 overflow-auto border-l border-line bg-panel">
        {selectedServer ? (
          <ServerDetailsPane
            key={selectedServer.id}
            server={selectedServer}
            onRemoved={() => {
              setSelectedId(null);
              setSelectedFallback(null);
            }}
          />
        ) : (
          <p className="p-6 text-sm text-muted">{t("online.selectHint")}</p>
        )}
      </aside>

      {addOpen && (
        <AddServerDialog
          pending={addServer.isPending}
          error={addServer.error?.message ?? null}
          onCancel={() => setAddOpen(false)}
          onAdd={(address) =>
            addServer.mutate(address, {
              onSuccess: (created) => {
                setAddOpen(false);
                setSelectedId(created.id);
                setSelectedFallback(created);
              },
            })
          }
        />
      )}
    </section>
  );
}
