import { mockIPC } from "@tauri-apps/api/mocks";
import type {
  AcRootCheck,
  AppInfo,
  CarDetails,
  ContentKind,
  CspCheck,
  CspInfo,
  CspJobStatus,
  CspRelease,
  DisabledItem,
  DriveSetup,
  EnvCheck,
  Facets,
  GameStatus,
  InstallChoice,
  JoinServerRequest,
  LibraryQuery,
  ModStatus,
  OnlineIdentity,
  OnlineStatus,
  RecentSetup,
  ScanStatus,
  ServerDetails,
  ServerQuery,
  ServerSummary,
  Settings,
  TrackDetails,
  UpdateStatus,
  UserDataSummary,
  WeatherInfo,
} from "../lib/api";
import { trackKey } from "../lib/library";
import { defaultDriveSetup } from "./fixtures";

export interface BackendCall {
  cmd: string;
  args: unknown;
}

export interface BackendOptions {
  detectedRoot?: string | null;
  env?: EnvCheck;
  envError?: string;
  rootCheck?: Record<string, AcRootCheck>;
  cars?: CarDetails[];
  tracks?: TrackDetails[];
  scan?: ScanStatus;
  driveSetup?: DriveSetup;
  weathers?: WeatherInfo[];
  recentSetups?: RecentSetup[];
  gameStatus?: GameStatus;
  gameAfterLaunch?: GameStatus;
  launchError?: string;
  modStatus?: ModStatus;
  modAfterAnalyze?: ModStatus;
  modAfterInstall?: ModStatus;
  analyzeError?: string;
  disabled?: DisabledItem[];
  contentError?: string;
  /** Keyed `${kind}:${id}` (track ids are track keys). */
  userTags?: Record<string, string[]>;
  onlineIdentity?: OnlineIdentity | null;
  onlineStatus?: OnlineStatus;
  servers?: ServerSummary[];
  serverDetails?: Record<string, ServerDetails>;
  addServerResult?: ServerSummary;
  addServerError?: string;
  joinError?: string;
  cspInfo?: CspInfo;
  cspAfterInstall?: CspInfo;
  cspError?: string;
  cspReleases?: CspRelease[];
  cspReleasesError?: string;
  cspJobStatus?: CspJobStatus;
  cspJobAfterDownload?: CspJobStatus;
  appInfo?: AppInfo;
  updateStatus?: UpdateStatus;
  updateError?: string;
  userDataSummary?: UserDataSummary;
  exportError?: string;
  importError?: string;
}

const DEFAULT_APP_INFO: AppInfo = {
  version: "0.1.0",
  dataDir: "C:\\Users\\me\\AppData\\Roaming\\Pitlane",
  logsDir: "C:\\Users\\me\\AppData\\Roaming\\Pitlane\\logs",
  backupsDir: "C:\\Users\\me\\AppData\\Roaming\\Pitlane\\backups",
};

const DEFAULT_USER_DATA_SUMMARY: UserDataSummary = {
  favourites: 3,
  userTags: 2,
  onlineServers: 1,
  sessions: 5,
};

const DEFAULT_CSP: CspInfo = {
  installed: false,
  enabled: false,
  version: null,
  build: null,
  disabledExternally: false,
  backups: [],
};

export const IDLE_CSP_JOB: CspJobStatus = {
  phase: "idle",
  version: null,
  downloadedKb: 0,
  totalKb: 0,
  error: null,
};

export const SAMPLE_CSP_RELEASES: CspRelease[] = [
  { version: "0.3.1", sizeMb: "140.76 MB", tag: "untested", recommended: false, latest: true },
  { version: "0.2.11", sizeMb: "119.12 MB", tag: "recommended", recommended: true, latest: false },
];

function evaluateCsp(required: number | null, csp: CspInfo): CspCheck {
  if (!required || required <= 0) return "notRequired";
  if (!csp.installed) return "missing";
  if (!csp.enabled) return "disabled";
  if (csp.build === null) return "unknown";
  return csp.build >= required ? "ok" : "outdated";
}

const DEFAULT_SETTINGS: Settings = { language: null, theme: "dark", acRoot: null, onboardingCompleted: false, lobbyUrl: null };
const IDLE_GAME: GameStatus = { phase: "idle", error: null, summary: null, logTail: [] };
const IDLE: ScanStatus = { running: false, done: 0, total: 0, cars: 0, tracks: 0, error: null };
export const IDLE_MOD: ModStatus = { phase: "idle", done: 0, total: 0, preview: null, result: null, error: null };
export const IDLE_ONLINE: OnlineStatus = {
  loading: false,
  pinging: false,
  pinged: 0,
  total: 0,
  stale: false,
  error: null,
  fetchedAt: null,
  serversCount: 0,
};

function matches(q: LibraryQuery, fields: (string | null | undefined)[], favourite: boolean, origin: string, tags: string[]) {
  const s = q.search.trim().toLowerCase();
  if (s && !fields.some((f) => f?.toLowerCase().includes(s))) return false;
  if (q.origin && q.origin !== origin) return false;
  if (q.userTag && !tags.includes(q.userTag)) return false;
  return !q.favouritesOnly || favourite;
}

function uniqueSorted(values: (string | null | undefined)[]): string[] {
  return [...new Set(values.filter((v): v is string => v != null))].sort((a, b) => a.localeCompare(b));
}

export function mockBackend(initial: Partial<Settings> = {}, opts: BackendOptions = {}) {
  const state = {
    // A test that only sets a game folder models an already-onboarded user.
    settings: { ...DEFAULT_SETTINGS, onboardingCompleted: Boolean(initial.acRoot), ...structuredClone(initial) } as Settings,
    favourites: { car: new Set<string>(), track: new Set<string>() },
    scan: opts.scan ?? IDLE,
    scansStarted: 0,
    driveSetup: structuredClone(opts.driveSetup ?? defaultDriveSetup),
    launches: [] as DriveSetup[],
    game: opts.gameStatus ?? IDLE_GAME,
    cars: [...(opts.cars ?? [])],
    tracks: [...(opts.tracks ?? [])],
    mod: opts.modStatus ?? IDLE_MOD,
    analyzed: [] as string[][],
    installs: [] as { job: number; choices: InstallChoice[] }[],
    disabled: [...(opts.disabled ?? [])],
    deleted: [] as { kind: ContentKind; id: string; disabled: boolean }[],
    userTags: structuredClone(opts.userTags ?? {}) as Record<string, string[]>,
    onlineStatus: structuredClone(
      opts.onlineStatus ?? { ...IDLE_ONLINE, serversCount: (opts.servers ?? []).length },
    ),
    servers: structuredClone(opts.servers ?? []) as ServerSummary[],
    serverDetails: structuredClone(opts.serverDetails ?? {}) as Record<string, ServerDetails>,
    refreshesStarted: 0,
    removedManualServers: [] as string[],
    joinedServers: [] as JoinServerRequest[],
    csp: structuredClone(opts.cspInfo ?? DEFAULT_CSP) as CspInfo,
    cspJob: structuredClone(opts.cspJobStatus ?? IDLE_CSP_JOB) as CspJobStatus,
    cspInstalls: [] as string[],
    cspDownloads: [] as string[],
    cspRollbacks: [] as string[],
    exportedPaths: [] as string[],
    importedPaths: [] as string[],
    openedAppDirs: [] as string[],
  };
  const calls: BackendCall[] = [];
  const stash = new Map<string, CarDetails | TrackDetails[]>();
  const tagsOf = (kind: ContentKind, id: string) => state.userTags[`${kind}:${id}`] ?? [];

  const carView = (c: CarDetails): CarDetails => ({
    ...c,
    summary: { ...c.summary, favourite: state.favourites.car.has(c.summary.id) },
  });
  const trackView = (t: TrackDetails): TrackDetails => ({
    ...t,
    summary: { ...t.summary, favourite: state.favourites.track.has(trackKey(t.summary.id, t.summary.layout)) },
  });

  mockIPC((cmd, rawArgs) => {
    const args = (rawArgs ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args });
    switch (cmd) {
      case "get_settings":
        return state.settings;
      case "set_settings":
        state.settings = args.settings as Settings;
        return null;
      case "detect_ac_root":
        return opts.detectedRoot ?? null;
      case "check_ac_root":
        return opts.rootCheck?.[args.path as string] ?? "ok";
      case "check_environment":
        if (opts.envError) throw { kind: "Io", message: opts.envError };
        return opts.env ?? { steam: true, vcRedist: true };
      case "get_app_info":
        return opts.appInfo ?? DEFAULT_APP_INFO;
      case "open_app_dir":
        state.openedAppDirs.push(args.kind as string);
        return null;
      case "export_user_data":
        if (opts.exportError) throw { kind: "Io", message: opts.exportError };
        state.exportedPaths.push(args.path as string);
        return opts.userDataSummary ?? DEFAULT_USER_DATA_SUMMARY;
      case "import_user_data":
        if (opts.importError) throw { kind: "Format", message: opts.importError };
        state.importedPaths.push(args.path as string);
        return opts.userDataSummary ?? DEFAULT_USER_DATA_SUMMARY;
      case "check_for_updates":
        if (opts.updateError) throw { kind: "Online", message: opts.updateError };
        return opts.updateStatus ?? { status: "upToDate", currentVersion: "0.1.0" };
      case "list_cars": {
        const q = args.query as LibraryQuery;
        return state.cars
          .map(carView)
          .filter((c) =>
            matches(q, [c.summary.name, c.summary.brand, c.summary.id], c.summary.favourite, c.summary.origin, tagsOf("car", c.summary.id)),
          )
          .map((c) => c.summary);
      }
      case "get_car":
        return state.cars.map(carView).find((c) => c.summary.id === args.id) ?? null;
      case "list_tracks": {
        const q = args.query as LibraryQuery;
        return state.tracks
          .map(trackView)
          .filter((t) =>
            matches(
              q,
              [t.summary.name, t.city, t.summary.id],
              t.summary.favourite,
              t.summary.origin,
              tagsOf("track", trackKey(t.summary.id, t.summary.layout)),
            ),
          )
          .map((t) => t.summary);
      }
      case "get_track":
        return state.tracks.map(trackView).find((t) => t.summary.id === args.id && t.summary.layout === args.layout) ?? null;
      case "library_facets": {
        const kind = args.kind as ContentKind;
        const userTags = uniqueSorted(
          Object.entries(state.userTags)
            .filter(([key]) => key.startsWith(`${kind}:`))
            .flatMap(([, tags]) => tags),
        );
        const facets: Facets =
          kind === "car"
            ? {
                brands: uniqueSorted(state.cars.map((c) => c.summary.brand)),
                classes: uniqueSorted(state.cars.map((c) => c.summary.class)),
                countries: [],
                tags: uniqueSorted(state.cars.flatMap((c) => c.tags)),
                userTags,
              }
            : {
                brands: [],
                classes: [],
                countries: uniqueSorted(state.tracks.map((t) => t.summary.country)),
                tags: uniqueSorted(state.tracks.flatMap((t) => t.tags)),
                userTags,
              };
        return facets;
      }
      case "set_favourite": {
        const set = state.favourites[args.kind as ContentKind];
        if (args.on) set.add(args.id as string);
        else set.delete(args.id as string);
        return null;
      }
      case "get_user_tags":
        return [...tagsOf(args.kind as ContentKind, args.id as string)].sort((a, b) => a.localeCompare(b));
      case "set_user_tag": {
        const key = `${args.kind as string}:${args.id as string}`;
        const tags = new Set(state.userTags[key] ?? []);
        if (args.on) tags.add(args.tag as string);
        else tags.delete(args.tag as string);
        state.userTags[key] = [...tags];
        return null;
      }
      case "start_scan":
        if (!state.settings.acRoot) return false;
        state.scansStarted += 1;
        return true;
      case "get_scan_status":
        return state.scan;
      case "get_drive_setup":
        return state.driveSetup;
      case "set_drive_setup":
        state.driveSetup = args.setup as DriveSetup;
        return null;
      case "list_weathers":
        return opts.weathers ?? [];
      case "recent_setups":
        return (opts.recentSetups ?? []).slice(0, args.limit as number);
      case "launch_game":
        if (opts.launchError) throw { kind: "Game", message: opts.launchError };
        state.driveSetup = args.setup as DriveSetup;
        state.launches.push(args.setup as DriveSetup);
        state.game = opts.gameAfterLaunch ?? { ...IDLE_GAME, phase: "running" };
        return null;
      case "get_game_status":
        return state.game;
      case "clear_game_status":
        state.game = IDLE_GAME;
        return true;
      case "get_mod_status":
        return state.mod;
      case "analyze_mods":
        if (opts.analyzeError) throw { kind: "Mod", message: opts.analyzeError };
        state.analyzed.push(args.paths as string[]);
        state.mod = opts.modAfterAnalyze ?? { ...IDLE_MOD, phase: "unpacking" };
        return state.analyzed.length;
      case "install_mods":
        state.installs.push({ job: args.job as number, choices: args.choices as InstallChoice[] });
        state.mod = opts.modAfterInstall ?? {
          ...IDLE_MOD,
          phase: "done",
          result: { installed: 1, replaced: 0, kept: 0, skipped: 0, backupDir: null },
        };
        return null;
      case "discard_mods":
        state.mod = IDLE_MOD;
        return true;
      case "list_disabled":
        return state.disabled;
      case "set_content_enabled": {
        if (opts.contentError) throw { kind: "Mod", message: opts.contentError };
        const kind = args.kind as ContentKind;
        const id = args.id as string;
        const key = `${kind}:${id}`;
        if (args.enabled) {
          state.disabled = state.disabled.filter((d) => !(d.kind === kind && d.id === id));
          const back = stash.get(key);
          if (back && kind === "car") state.cars.push(back as CarDetails);
          if (back && kind === "track") state.tracks.push(...(back as TrackDetails[]));
        } else if (kind === "car") {
          const car = state.cars.find((c) => c.summary.id === id);
          if (car) {
            stash.set(key, car);
            state.cars = state.cars.filter((c) => c !== car);
            state.disabled.push({ kind, id, name: car.summary.name });
          }
        } else {
          const layouts = state.tracks.filter((t) => t.summary.id === id);
          if (layouts.length > 0) {
            stash.set(key, layouts);
            state.tracks = state.tracks.filter((t) => t.summary.id !== id);
            state.disabled.push({ kind, id, name: layouts[0].summary.name });
          }
        }
        return null;
      }
      case "delete_content": {
        if (opts.contentError) throw { kind: "Mod", message: opts.contentError };
        const kind = args.kind as ContentKind;
        const id = args.id as string;
        const disabled = args.disabled as boolean;
        state.deleted.push({ kind, id, disabled });
        if (disabled) state.disabled = state.disabled.filter((d) => !(d.kind === kind && d.id === id));
        else if (kind === "car") state.cars = state.cars.filter((c) => c.summary.id !== id);
        else state.tracks = state.tracks.filter((t) => t.summary.id !== id);
        return null;
      }
      case "get_csp_info":
        return state.csp;
      case "list_csp_releases":
        if (opts.cspReleasesError) throw { kind: "Csp", message: opts.cspReleasesError };
        return structuredClone(opts.cspReleases ?? SAMPLE_CSP_RELEASES);
      case "get_csp_job_status":
        return state.cspJob;
      case "download_and_install_csp": {
        if (opts.cspError) throw { kind: "Csp", message: opts.cspError };
        const version = args.version as string;
        state.cspDownloads.push(version);
        state.cspJob = structuredClone(
          opts.cspJobAfterDownload ?? {
            phase: "downloading",
            version,
            downloadedKb: 51_200,
            totalKb: 121_979,
            error: null,
          },
        );
        return null;
      }
      case "cancel_csp_download":
        state.cspJob = structuredClone(IDLE_CSP_JOB);
        return true;
      case "clear_csp_job_status":
        state.cspJob = structuredClone(IDLE_CSP_JOB);
        return true;
      case "install_csp": {
        if (opts.cspError) throw { kind: "Csp", message: opts.cspError };
        const archivePath = args.archivePath as string;
        state.cspInstalls.push(archivePath);
        state.csp = structuredClone(
          opts.cspAfterInstall ?? {
            installed: true,
            enabled: true,
            version: "0.3.1",
            build: 4100,
            disabledExternally: false,
            backups: [
              {
                id: "20261206-130000",
                createdAt: 1_796_562_000,
                version: state.csp.version,
                build: state.csp.build,
                hadDwrite: state.csp.installed,
                hadExtension: state.csp.installed,
              },
              ...state.csp.backups,
            ],
          },
        );
        return state.csp;
      }
      case "set_csp_enabled": {
        if (opts.cspError) throw { kind: "Csp", message: opts.cspError };
        state.csp = {
          ...state.csp,
          enabled: Boolean(args.enabled),
          disabledExternally: false,
        };
        return state.csp;
      }
      case "rollback_csp": {
        if (opts.cspError) throw { kind: "Csp", message: opts.cspError };
        const backupId = args.backupId as string;
        state.cspRollbacks.push(backupId);
        const snap = state.csp.backups.find((b) => b.id === backupId);
        if (!snap) throw { kind: "Csp", message: `CSP backup ${backupId} not found` };
        state.csp = {
          ...state.csp,
          installed: snap.hadDwrite || snap.hadExtension,
          enabled: snap.hadDwrite && snap.hadExtension,
          version: snap.version,
          build: snap.build,
          disabledExternally: false,
        };
        return state.csp;
      }
      case "get_online_identity":
        return opts.onlineIdentity !== undefined
          ? opts.onlineIdentity
          : { guid: "76561198000000001", name: "TestDriver" };
      case "get_online_status":
        return state.onlineStatus;
      case "refresh_servers":
        state.refreshesStarted += 1;
        return true;
      case "list_servers": {
        const q = args.query as ServerQuery;
        const countries = uniqueSorted(state.servers.map((s) => (s.country ? s.country : null)));
        const needle = q.search.trim().toLowerCase();
        const filtered = state.servers.filter((s) => {
          if (q.haveAllContent && !s.hasAllContent) return false;
          if (q.noPassword && s.password) return false;
          if (q.nonEmpty && s.clients === 0) return false;
          if (q.favouritesOnly && !s.favourite) return false;
          if (q.country && s.country.toLowerCase() !== q.country.toLowerCase()) return false;
          if (
            needle &&
            ![s.name, s.trackName, s.trackRaw, s.id, ...s.cars].some((v) => v.toLowerCase().includes(needle))
          ) {
            return false;
          }
          return true;
        });
        filtered.sort((a, b) => {
          if (q.sort === "ping") {
            return (a.pingMs ?? 999_999) - (b.pingMs ?? 999_999);
          }
          if (q.sort === "name") return a.name.localeCompare(b.name);
          return b.clients - a.clients;
        });
        return {
          servers: filtered.map((s) => ({ ...s, cspStatus: evaluateCsp(s.cspRequired, state.csp) })),
          countries,
          totalUnfiltered: state.servers.length,
        };
      }
      case "get_server_details": {
        const id = `${args.ip as string}:${args.httpPort as number}`;
        const existing = state.serverDetails[id];
        if (existing) {
          const live = state.servers.find((s) => s.id === id);
          const summary = live ?? existing.summary;
          const cspStatus = evaluateCsp(existing.cspRequired, state.csp);
          return {
            ...existing,
            summary: { ...summary, cspStatus },
            cspStatus,
            installedCspVersion: state.csp.version,
            installedCspBuild: state.csp.build,
          };
        }
        const summary = state.servers.find((s) => s.id === id);
        if (!summary) throw { kind: "Online", message: `cannot reach ${id}` };
        const cspStatus = evaluateCsp(summary.cspRequired, state.csp);
        return {
          summary: { ...summary, cspStatus },
          trackId: summary.trackRaw,
          layout: "",
          hasTrack: summary.hasAllContent,
          pickup: true,
          timeLeftSeconds: 0,
          sessions: [],
          players: [],
          freeCars: [],
          missing: [],
          description: null,
          weather: null,
          ambientTemp: null,
          roadTemp: null,
          grip: null,
          cspRequired: summary.cspRequired,
          cspStatus,
          installedCspVersion: state.csp.version,
          installedCspBuild: state.csp.build,
          warning: null,
        } satisfies ServerDetails;
      }
      case "add_server": {
        if (opts.addServerError) throw { kind: "Online", message: opts.addServerError };
        const added: ServerSummary = opts.addServerResult ?? {
          id: "127.0.0.1:18081",
          ip: "127.0.0.1",
          httpPort: 18081,
          udpPort: 19601,
          name: `Added ${args.address as string}`,
          trackRaw: "spa",
          trackName: "Spa-Francorchamps",
          cars: ["ks_mazda_mx5_cup"],
          clients: 2,
          maxClients: 16,
          pingMs: 12,
          password: false,
          country: "Germany",
          countryCode: "DE",
          hasAllContent: true,
          missingCount: 0,
          favourite: false,
          manual: true,
          cspRequired: null,
          cspStatus: "notRequired",
        };
        state.servers = [added, ...state.servers.filter((s) => s.id !== added.id)];
        return added;
      }
      case "remove_manual_server": {
        const id = args.id as string;
        state.removedManualServers.push(id);
        state.servers = state.servers.filter((s) => s.id !== id);
        return null;
      }
      case "set_server_favourite": {
        const id = `${args.ip as string}:${args.httpPort as number}`;
        state.servers = state.servers.map((s) => (s.id === id ? { ...s, favourite: Boolean(args.on) } : s));
        return null;
      }
      case "join_server": {
        if (opts.joinError) throw { kind: "Game", message: opts.joinError };
        state.joinedServers.push(args.request as JoinServerRequest);
        state.game = opts.gameAfterLaunch ?? { ...IDLE_GAME, phase: "running" };
        return null;
      }
      default:
        if (cmd.startsWith("plugin:")) return null;
        throw new Error(`unmocked command: ${cmd}`);
    }
  });
  return { state, calls };
}
