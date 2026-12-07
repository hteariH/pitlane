import {
  createHashHistory,
  createRootRoute,
  createRoute,
  createRouter,
  redirect,
  type RouterHistory,
} from "@tanstack/react-router";
import { Shell } from "./components/Shell";
import { DrivePage } from "./pages/drive/DrivePage";
import { LibraryPage } from "./pages/library/LibraryPage";
import { ModsPage } from "./pages/mods/ModsPage";
import { OnlinePage } from "./pages/online/OnlinePage";
import { SettingsPage } from "./pages/SettingsPage";

const rootRoute = createRootRoute({ component: Shell });

const indexRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/",
  beforeLoad: () => {
    throw redirect({ to: "/drive" });
  },
});

const driveRoute = createRoute({ getParentRoute: () => rootRoute, path: "/drive", component: DrivePage });

const libraryRoute = createRoute({ getParentRoute: () => rootRoute, path: "/library", component: LibraryPage });

const onlineRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/online",
  validateSearch: (search: Record<string, unknown>) => ({
    server: typeof search.server === "string" && search.server ? search.server : undefined,
  }),
  component: function OnlineRouteView() {
    const { server } = onlineRoute.useSearch();
    return <OnlinePage initialServerId={server} />;
  },
});

const modsRoute = createRoute({ getParentRoute: () => rootRoute, path: "/mods", component: ModsPage });

const settingsRoute = createRoute({ getParentRoute: () => rootRoute, path: "/settings", component: SettingsPage });

export const routeTree = rootRoute.addChildren([
  indexRoute,
  driveRoute,
  libraryRoute,
  onlineRoute,
  modsRoute,
  settingsRoute,
]);

export function createAppRouter(history?: RouterHistory) {
  return createRouter({ routeTree, history: history ?? createHashHistory() });
}

declare module "@tanstack/react-router" {
  interface Register {
    router: ReturnType<typeof createAppRouter>;
  }
}
