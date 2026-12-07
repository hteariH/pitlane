import { useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { error as logError } from "@tauri-apps/plugin-log";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { Search } from "lucide-react";
import { useEffect, useState, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { useApplyDriveSetup, useRecentSetups } from "../lib/drive";
import { EMPTY_QUERY, trackKey, useCars, useStartScan, useTracks } from "../lib/library";
import { api } from "../lib/api";
import { analyzeSources, chooseSources, isModBusy } from "../lib/mods";
import { EMPTY_SERVER_QUERY, useServers } from "../lib/online";
import { useSettings } from "../lib/settings";

type Group = "commands" | "cars" | "tracks" | "servers";
interface Item {
  id: string;
  group: Group;
  label: string;
  run: () => void;
}

const PAGES = [
  ["/drive", "nav.drive"],
  ["/library", "nav.library"],
  ["/online", "nav.online"],
  ["/mods", "nav.mods"],
  ["/settings", "nav.settings"],
] as const;

export function CommandPalette() {
  const [open, setOpen] = useState(false);
  useEffect(() => {
    const onKey = (e: globalThis.KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setOpen((o) => !o);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  return open ? <PaletteDialog onClose={() => setOpen(false)} /> : null;
}

function PaletteDialog({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const search = query.trim();
  const searching = search.length >= 2;
  const cars = useCars({ ...EMPTY_QUERY, search }, searching);
  const tracks = useTracks({ ...EMPTY_QUERY, search }, searching);
  const servers = useServers({ ...EMPTY_SERVER_QUERY, search }, searching);
  const { data: settings } = useSettings();
  const { data: recent } = useRecentSetups();
  const apply = useApplyDriveSetup();
  const startScan = useStartScan();
  const queryClient = useQueryClient();

  const commands: Item[] = [
    ...PAGES.map(([to, key]) => ({
      id: `go:${to}`,
      group: "commands" as const,
      label: t("palette.goTo", { page: t(key) }),
      run: () => void navigate({ to }),
    })),
  ];
  const last = recent?.[0];
  if (last) {
    commands.push({
      id: "restore",
      group: "commands",
      label: t("palette.restoreLast"),
      run: () => {
        void apply(() => last.setup);
        void navigate({ to: "/drive" });
      },
    });
  }
  const root = settings?.acRoot;
  if (root) {
    commands.push(
      { id: "open-folder", group: "commands", label: t("palette.openGameFolder"), run: () => void revealItemInDir(root) },
      { id: "rescan", group: "commands", label: t("palette.rescan"), run: () => startScan.mutate() },
      {
        id: "install-mod",
        group: "commands",
        label: t("palette.installMod"),
        // The palette is gone when this runs, so it uses plain functions instead of hooks.
        run: () => {
          void navigate({ to: "/mods" });
          // Same guard as drops: no new analysis while a job is running or a preview is open.
          const free = async () => {
            const status = await api.getModStatus();
            return !isModBusy(status) && status.phase !== "ready";
          };
          free()
            .then((ok) => (ok ? chooseSources("archive", t("mods.archives")) : null))
            .then(async (paths) => {
              if (paths && (await free())) await analyzeSources(queryClient, paths);
            })
            .catch((e: unknown) => void logError(`installing a mod from the palette failed: ${String(e)}`));
        },
      },
    );
  }

  const lower = search.toLowerCase();
  const items: Item[] = [
    ...commands.filter((c) => !lower || c.label.toLowerCase().includes(lower)),
    ...(searching ? cars.data ?? [] : []).slice(0, 5).map((c) => ({
      id: `car:${c.id}`,
      group: "cars" as const,
      label: c.name,
      run: () => {
        void apply((s) => ({ ...s, carId: c.id, skinId: null }));
        void navigate({ to: "/drive" });
      },
    })),
    ...(searching ? tracks.data ?? [] : []).slice(0, 5).map((tr) => ({
      id: `track:${trackKey(tr.id, tr.layout)}`,
      group: "tracks" as const,
      label: tr.name,
      run: () => {
        void apply((s) => ({ ...s, trackId: tr.id, layout: tr.layout }));
        void navigate({ to: "/drive" });
      },
    })),
    ...(searching ? servers.data?.servers ?? [] : []).slice(0, 5).map((srv) => ({
      id: `server:${srv.id}`,
      group: "servers" as const,
      label: srv.name,
      run: () => {
        void navigate({ to: "/online", search: { server: srv.id } });
      },
    })),
  ];
  const activeIndex = Math.min(active, Math.max(items.length - 1, 0));

  const runItem = (item: Item) => {
    onClose();
    item.run();
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      setActive(Math.min(activeIndex + 1, items.length - 1));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActive(Math.max(activeIndex - 1, 0));
    } else if (e.key === "Enter" && items[activeIndex]) {
      e.preventDefault();
      runItem(items[activeIndex]);
    }
  };

  const groups: Group[] = ["commands", "cars", "tracks", "servers"];
  return (
    <div className="fixed inset-0 z-50 flex items-start justify-center bg-black/50 pt-24" onKeyDown={onKeyDown} onClick={onClose}>
      <div
        role="dialog"
        aria-modal="true"
        aria-label={t("palette.title")}
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-xl overflow-hidden rounded-xl border border-line bg-panel shadow-2xl"
      >
        <div className="flex items-center gap-2 border-b border-line px-3">
          <Search size={16} className="text-muted" aria-hidden />
          <input
            autoFocus
            aria-label={t("palette.search")}
            placeholder={t("palette.search")}
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setActive(0);
            }}
            aria-controls="palette-list"
            aria-activedescendant={items[activeIndex] ? `palette-${items[activeIndex].id}` : undefined}
            className="w-full bg-transparent py-3 text-sm outline-none"
          />
        </div>
        <ul id="palette-list" role="listbox" aria-label={t("palette.title")} className="max-h-96 overflow-auto py-1">
          {items.length === 0 && <li className="px-4 py-3 text-sm text-muted">{t("palette.empty")}</li>}
          {groups.map((group) => {
            const groupItems = items.filter((i) => i.group === group);
            if (groupItems.length === 0) return null;
            return (
              <li key={group} role="presentation">
                <div className="px-4 pt-2 pb-1 text-xs text-muted">{t(`palette.${group}`)}</div>
                <ul role="presentation">
                  {groupItems.map((item) => {
                    const index = items.indexOf(item);
                    return (
                      <li
                        key={item.id}
                        id={`palette-${item.id}`}
                        role="option"
                        aria-selected={index === activeIndex}
                        onMouseEnter={() => setActive(index)}
                        onClick={() => runItem(item)}
                        className={`cursor-pointer px-4 py-2 text-sm ${index === activeIndex ? "bg-accent text-accent-text" : ""}`}
                      >
                        {item.label}
                      </li>
                    );
                  })}
                </ul>
              </li>
            );
          })}
        </ul>
      </div>
    </div>
  );
}
