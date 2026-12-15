import {
  commands,
  type AcRootCheck,
  type AppDir,
  type AppError,
  type AppInfo,
  type CarDetails,
  type CarSummary,
  type ContentKind,
  type CspBackup_Serialize,
  type CspInfo_Serialize,
  type CspJobStatus_Serialize,
  type CspRelease_Serialize,
  type DisabledItem,
  type DriveSetup,
  type EnvCheck,
  type Facets,
  type GameStatus,
  type InstallChoice,
  type JoinServerRequest,
  type LibraryQuery,
  type MissingContent_Serialize,
  type ModStatus,
  type OnlineIdentity,
  type OnlineStatus_Serialize,
  type RecentSetup,
  type ScanStatus,
  type ServerDetails_Serialize,
  type ServerListPage_Serialize,
  type ServerQuery_Deserialize,
  type ServerSummary_Serialize,
  type Settings_Serialize,
  type TrackDetails,
  type TrackSummary,
  type UpdateStatus_Serialize,
  type UserDataSummary,
  type WeatherInfo,
} from "../bindings";

export type Settings = Settings_Serialize;
export type CspBackup = CspBackup_Serialize;
export type CspInfo = CspInfo_Serialize;
export type CspJobStatus = CspJobStatus_Serialize;
export type CspRelease = CspRelease_Serialize;
export type OnlineStatus = OnlineStatus_Serialize;
export type ServerSummary = ServerSummary_Serialize;
export type ServerDetails = ServerDetails_Serialize;
export type ServerListPage = ServerListPage_Serialize;
export type ServerQuery = Required<ServerQuery_Deserialize>;
export type MissingContent = MissingContent_Serialize;
export type UpdateStatus = UpdateStatus_Serialize;

export type {
  AcRootCheck,
  AppDir,
  AppInfo,
  AssistLevel,
  AssistPreset,
  Assists,
  CarDetails,
  CarSummary,
  Conditions,
  ContentKind,
  CspCheck,
  CspJobPhase,
  DisabledItem,
  DriveMode,
  DriveSetup,
  EnvCheck,
  Facets,
  FreeCarSlot,
  GamePhase,
  GameStatus,
  GripPreset,
  InstallChoice,
  InstallResult,
  ItemInfo,
  JoinServerRequest,
  LapTime,
  LibraryQuery,
  MissingKind,
  ModAction,
  ModErrorCode,
  ModFailure,
  ModKind,
  ModPhase,
  ModPreview,
  ModStatus,
  OnlineIdentity,
  Origin,
  PreviewItem,
  RaceOptions,
  RecentSetup,
  ScanStatus,
  ServerPlayer,
  ServerSession,
  ServerSort,
  SessionKind,
  SessionSummary,
  SkinSummary,
  TrackDetails,
  TrackSummary,
  UserDataSummary,
  WeatherInfo,
} from "../bindings";

type Result<T, E> = { status: "ok"; data: T } | { status: "error"; error: E };

function isAppError(detail: unknown): detail is AppError {
  return (
    typeof detail === "object" &&
    detail !== null &&
    typeof (detail as { kind?: unknown }).kind === "string"
  );
}

function describeError(detail: unknown): string {
  if (!isAppError(detail)) return `Unknown: ${String(detail)}`;
  if (!("message" in detail)) return detail.kind;
  // Launch, mod, CSP and online errors are already phrased for the user.
  return detail.kind === "Game" ||
    detail.kind === "Mod" ||
    detail.kind === "Online" ||
    detail.kind === "Csp"
    ? detail.message
    : `${detail.kind}: ${detail.message}`;
}

export class ApiError extends Error {
  /** An AppError from the backend, or whatever else Tauri rejected with (e.g. a plain string). */
  constructor(public readonly detail: AppError | unknown) {
    super(describeError(detail));
    this.name = "ApiError";
  }
}

export function unwrap<T>(result: Result<T, AppError>): T {
  if (result.status === "ok") return result.data;
  throw new ApiError(result.error);
}

export const api = {
  getSettings: async (): Promise<Settings> => unwrap(await commands.getSettings()),
  setSettings: async (settings: Settings): Promise<void> => {
    unwrap(await commands.setSettings(settings));
  },
  detectAcRoot: async (): Promise<string | null> => unwrap(await commands.detectAcRoot()),
  checkAcRoot: async (path: string): Promise<AcRootCheck> => unwrap(await commands.checkAcRoot(path)),
  checkEnvironment: async (): Promise<EnvCheck> => unwrap(await commands.checkEnvironment()),
  getAppInfo: async (): Promise<AppInfo> => unwrap(await commands.getAppInfo()),
  openAppDir: async (kind: AppDir): Promise<void> => {
    unwrap(await commands.openAppDir(kind));
  },
  exportUserData: async (path: string): Promise<UserDataSummary> => unwrap(await commands.exportUserData(path)),
  importUserData: async (path: string): Promise<UserDataSummary> => unwrap(await commands.importUserData(path)),
  checkForUpdates: async (): Promise<UpdateStatus> => unwrap(await commands.checkForUpdates()),
  listCars: async (q: LibraryQuery): Promise<CarSummary[]> => unwrap(await commands.listCars(q)),
  getCar: async (id: string): Promise<CarDetails | null> => unwrap(await commands.getCar(id)),
  listTracks: async (q: LibraryQuery): Promise<TrackSummary[]> => unwrap(await commands.listTracks(q)),
  getTrack: async (id: string, layout: string): Promise<TrackDetails | null> =>
    unwrap(await commands.getTrack(id, layout)),
  libraryFacets: async (kind: ContentKind): Promise<Facets> => unwrap(await commands.libraryFacets(kind)),
  setFavourite: async (kind: ContentKind, id: string, on: boolean): Promise<void> => {
    unwrap(await commands.setFavourite(kind, id, on));
  },
  startScan: async (): Promise<boolean> => unwrap(await commands.startScan()),
  getScanStatus: async (): Promise<ScanStatus> => unwrap(await commands.getScanStatus()),
  getDriveSetup: async (): Promise<DriveSetup> => unwrap(await commands.getDriveSetup()),
  setDriveSetup: async (setup: DriveSetup): Promise<void> => {
    unwrap(await commands.setDriveSetup(setup));
  },
  listWeathers: async (): Promise<WeatherInfo[]> => unwrap(await commands.listWeathers()),
  recentSetups: async (limit: number): Promise<RecentSetup[]> => unwrap(await commands.recentSetups(limit)),
  launchGame: async (setup: DriveSetup): Promise<void> => {
    unwrap(await commands.launchGame(setup));
  },
  getGameStatus: async (): Promise<GameStatus> => unwrap(await commands.getGameStatus()),
  clearGameStatus: async (): Promise<boolean> => unwrap(await commands.clearGameStatus()),
  getUserTags: async (kind: ContentKind, id: string): Promise<string[]> => unwrap(await commands.getUserTags(kind, id)),
  setUserTag: async (kind: ContentKind, id: string, tag: string, on: boolean): Promise<void> => {
    unwrap(await commands.setUserTag(kind, id, tag, on));
  },
  analyzeMods: async (paths: string[]): Promise<number> => unwrap(await commands.analyzeMods(paths)),
  getModStatus: async (): Promise<ModStatus> => unwrap(await commands.getModStatus()),
  installMods: async (job: number, choices: InstallChoice[]): Promise<void> => {
    unwrap(await commands.installMods(job, choices));
  },
  discardMods: async (): Promise<boolean> => unwrap(await commands.discardMods()),
  listDisabled: async (): Promise<DisabledItem[]> => unwrap(await commands.listDisabled()),
  setContentEnabled: async (kind: ContentKind, id: string, enabled: boolean): Promise<void> => {
    unwrap(await commands.setContentEnabled(kind, id, enabled));
  },
  deleteContent: async (kind: ContentKind, id: string, disabled: boolean): Promise<void> => {
    unwrap(await commands.deleteContent(kind, id, disabled));
  },
  getCspInfo: async (): Promise<CspInfo> => unwrap(await commands.getCspInfo()),
  listCspReleases: async (): Promise<CspRelease[]> => unwrap(await commands.listCspReleases()),
  getCspJobStatus: async (): Promise<CspJobStatus> => unwrap(await commands.getCspJobStatus()),
  downloadAndInstallCsp: async (version: string): Promise<void> => {
    unwrap(await commands.downloadAndInstallCsp(version));
  },
  cancelCspDownload: async (): Promise<boolean> => unwrap(await commands.cancelCspDownload()),
  clearCspJobStatus: async (): Promise<boolean> => unwrap(await commands.clearCspJobStatus()),
  installCsp: async (archivePath: string): Promise<CspInfo> => unwrap(await commands.installCsp(archivePath)),
  setCspEnabled: async (enabled: boolean): Promise<CspInfo> => unwrap(await commands.setCspEnabled(enabled)),
  rollbackCsp: async (backupId: string): Promise<CspInfo> => unwrap(await commands.rollbackCsp(backupId)),
  getOnlineIdentity: async (): Promise<OnlineIdentity | null> => unwrap(await commands.getOnlineIdentity()),
  getOnlineStatus: async (): Promise<OnlineStatus> => unwrap(await commands.getOnlineStatus()),
  refreshServers: async (): Promise<boolean> => unwrap(await commands.refreshServers()),
  listServers: async (q: ServerQuery): Promise<ServerListPage> => unwrap(await commands.listServers(q)),
  getServerDetails: async (ip: string, httpPort: number): Promise<ServerDetails> =>
    unwrap(await commands.getServerDetails(ip, httpPort)),
  addServer: async (address: string): Promise<ServerSummary> => unwrap(await commands.addServer(address)),
  removeManualServer: async (id: string): Promise<void> => {
    unwrap(await commands.removeManualServer(id));
  },
  setServerFavourite: async (ip: string, httpPort: number, name: string, on: boolean): Promise<void> => {
    unwrap(await commands.setServerFavourite(ip, httpPort, name, on));
  },
  joinServer: async (request: JoinServerRequest): Promise<void> => {
    unwrap(await commands.joinServer(request));
  },
};
