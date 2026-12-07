import { openUrl } from "@tauri-apps/plugin-opener";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { IDLE_ONLINE, mockBackend } from "../../test/backend";
import { sampleServerDetails, sampleServers } from "../../test/fixtures";
import { renderApp } from "../../test/render";

const withGame = { acRoot: "D:\\AC" };
const onlineData = { servers: sampleServers, serverDetails: sampleServerDetails };

describe("OnlinePage", () => {
  it("asks for the game folder when none is set", async () => {
    mockBackend({}, onlineData);
    renderApp("/online");
    expect(await screen.findByRole("heading", { name: "Where is Assetto Corsa installed?" })).toBeInTheDocument();
  });

  it("lists servers, filters by content/password/non-empty/favourites/country and sorts", async () => {
    mockBackend(withGame, onlineData);
    renderApp("/online");
    const table = await screen.findByRole("table", { name: "Servers" });
    expect(within(table).getAllByRole("row")).toHaveLength(4); // header + 3 servers

    await userEvent.click(screen.getByRole("button", { name: "My content only" }));
    await waitFor(() => expect(within(table).getAllByRole("row")).toHaveLength(3));
    expect(screen.queryByText("Nordschleife Mod League")).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Not empty" }));
    await waitFor(() => expect(within(table).getAllByRole("row")).toHaveLength(2));
    expect(screen.getByText("Spa MX-5 Cup")).toBeInTheDocument();

    // Favourite Spa MX-5 Cup and filter by Favourites.
    await userEvent.click(screen.getByRole("button", { name: "Favourite Spa MX-5 Cup" }));
    await userEvent.click(screen.getByRole("button", { name: "My content only" }));
    await userEvent.click(screen.getByRole("button", { name: "Not empty" }));
    await userEvent.click(screen.getByRole("button", { name: "Favourites" }));
    await waitFor(() => expect(within(table).getAllByRole("row")).toHaveLength(2));
    expect(screen.getByText("Spa MX-5 Cup")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Favourites" }));
    await userEvent.selectOptions(screen.getByLabelText("Country"), "Italy");
    await waitFor(() => expect(within(table).getAllByRole("row")).toHaveLength(2));
    expect(screen.getByText("Nordschleife Mod League")).toBeInTheDocument();

    await userEvent.selectOptions(screen.getByLabelText("Country"), "");
    await userEvent.selectOptions(screen.getByLabelText("Sort servers"), "ping");
    await waitFor(() => {
      const rows = within(table).getAllByRole("row");
      expect(rows[1]).toHaveTextContent("Nordschleife Mod League");
    });
  });

  it("shows details, players, sessions and joins a ready server", async () => {
    const backend = mockBackend(withGame, onlineData);
    renderApp("/online");
    await userEvent.click(await screen.findByRole("button", { name: /^Spa MX-5 Cup/ }));

    expect(await screen.findByRole("heading", { name: "Spa MX-5 Cup" })).toBeInTheDocument();
    expect(await screen.findByText("Clean public track day at Spa.")).toBeInTheDocument();
    expect(screen.getByText("Elena")).toBeInTheDocument();
    expect(screen.getByRole("list", { name: "Sessions" })).toHaveTextContent("Practice");

    await userEvent.selectOptions(screen.getByLabelText("Skin"), "02_blue");
    await userEvent.click(screen.getByRole("button", { name: "Join" }));

    await waitFor(() =>
      expect(backend.state.joinedServers).toEqual([
        {
          ip: "10.0.0.1",
          httpPort: 8081,
          udpPort: 9600,
          serverName: "Spa MX-5 Cup",
          trackId: "spa",
          layout: "",
          carId: "ks_mazda_mx5_cup",
          skinId: "02_blue",
          password: "",
        },
      ]),
    );
    expect(await screen.findByRole("button", { name: "In game" })).toBeDisabled();
  });

  it("shows missing content download links, CSP requirement and disables Join when content is missing", async () => {
    mockBackend(withGame, onlineData);
    renderApp("/online");
    await userEvent.click(await screen.findByRole("button", { name: /^Nordschleife Mod League/ }));

    expect(await screen.findByText("Requires CSP build 2144+")).toBeInTheDocument();
    expect(screen.getByText("Custom Shaders Patch is not installed.")).toBeInTheDocument();
    const missing = screen.getByRole("list", { name: "Missing content" });
    expect(within(missing).getByText(/mod_gt3_2026/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Join" })).toBeDisabled();

    await userEvent.click(within(missing).getByRole("button", { name: "Download" }));
    expect(vi.mocked(openUrl)).toHaveBeenCalledWith("https://example.com/mods/mod_gt3_2026.zip");
  });

  it("enables disabled CSP inline from server details and navigates to Mods when outdated", async () => {
    const backend = mockBackend(withGame, {
      ...onlineData,
      cspInfo: {
        installed: true,
        enabled: false,
        version: "0.2.11",
        build: 3462,
        disabledExternally: false,
        backups: [],
      },
    });
    renderApp("/online");
    await userEvent.click(await screen.findByRole("button", { name: /^Nordschleife Mod League/ }));

    expect(await screen.findByText("CSP (v0.2.11 (build 3462)) is installed, but currently disabled.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Enable CSP" }));
    await waitFor(() => expect(backend.state.csp.enabled).toBe(true));
    expect(await screen.findByText("Installed: v0.2.11 (build 3462)")).toBeInTheDocument();
  });

  it("shows Update CSP button for outdated CSP and navigates to Mods", async () => {
    mockBackend(withGame, {
      ...onlineData,
      cspInfo: {
        installed: true,
        enabled: true,
        version: "0.1.79",
        build: 2100,
        disabledExternally: false,
        backups: [],
      },
    });
    renderApp("/online");
    await userEvent.click(await screen.findByRole("button", { name: /^Nordschleife Mod League/ }));

    expect(
      await screen.findByText("Installed: v0.1.79 (build 2100). An update is required."),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Update CSP" }));
    expect(await screen.findByRole("heading", { name: "Custom Shaders Patch" })).toBeInTheDocument();
  });

  it("adds a server by IP and removes a manual server", async () => {
    const backend = mockBackend(withGame, onlineData);
    renderApp("/online");
    await userEvent.click(await screen.findByRole("button", { name: "Add by IP" }));
    const dialog = await screen.findByRole("dialog", { name: "Add server by IP" });
    await userEvent.type(within(dialog).getByLabelText("Server address"), "127.0.0.1:18081");
    await userEvent.click(within(dialog).getByRole("button", { name: "Add server" }));

    expect(await screen.findByRole("heading", { name: "Added 127.0.0.1:18081" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remove server" }));
    await waitFor(() => expect(backend.state.removedManualServers).toEqual(["127.0.0.1:18081"]));
    expect(await screen.findByText("Select a server to inspect players, content and join.")).toBeInTheDocument();
  });

  it("shows a stale banner when the lobby could not be reached", async () => {
    mockBackend(withGame, {
      ...onlineData,
      onlineStatus: { ...IDLE_ONLINE, stale: true, error: "lobby timeout", serversCount: 3 },
    });
    renderApp("/online");
    expect(await screen.findByText(/Could not refresh the lobby \(lobby timeout\)/)).toBeInTheDocument();
  });

  it("is translated to Ukrainian", async () => {
    mockBackend({ ...withGame, language: "uk" }, onlineData);
    renderApp("/online");
    expect(await screen.findByRole("heading", { name: "Онлайн" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Додати за IP" })).toBeInTheDocument();
  });
});
