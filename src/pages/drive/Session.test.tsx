import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { DriveSetup, GameStatus } from "../../lib/api";
import { mockBackend } from "../../test/backend";
import { defaultDriveSetup, sampleCars, sampleTracks, sampleWeathers } from "../../test/fixtures";
import { renderApp } from "../../test/render";

const withGame = { acRoot: "D:\\AC" };
const ready: DriveSetup = { ...defaultDriveSetup, carId: "ks_mazda_mx5_cup", trackId: "spa" };
const data = { cars: sampleCars, tracks: sampleTracks, weathers: sampleWeathers };
const finished: GameStatus = {
  phase: "finished",
  error: null,
  logTail: [],
  summary: {
    bestLapMs: 118123,
    position: 2,
    cars: 4,
    laps: [
      { lap: 1, timeMs: 120500, cuts: 0 },
      { lap: 2, timeMs: 118123, cuts: 1 },
    ],
  },
};

describe("DrivePage — session", () => {
  it("disables Go until car and track are chosen", async () => {
    mockBackend(withGame, data);
    renderApp("/drive");
    expect(await screen.findByRole("button", { name: "Go" })).toBeDisabled();
  });

  it("launches with the current setup and shows the in-game state", async () => {
    const backend = mockBackend(withGame, { ...data, driveSetup: ready });
    renderApp("/drive");
    await userEvent.click(await screen.findByRole("button", { name: "Go" }));
    await waitFor(() => expect(backend.state.launches).toHaveLength(1));
    expect(backend.state.launches[0]).toMatchObject({ carId: "ks_mazda_mx5_cup", trackId: "spa" });
    expect(await screen.findByText("In game")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Go" })).toBeDisabled();
  });

  it("disables Go while a mod install is running", async () => {
    mockBackend(withGame, {
      ...data,
      driveSetup: ready,
      modStatus: { phase: "installing", done: 1, total: 5, preview: null, result: null, error: null },
    });
    renderApp("/drive");
    const go = await screen.findByRole("button", { name: "Go" });
    await waitFor(() => expect(go).toBeDisabled());
  });

  it("shows launch errors", async () => {
    mockBackend(withGame, { ...data, driveSetup: ready, launchError: "the game folder is not set or not valid" });
    renderApp("/drive");
    await userEvent.click(await screen.findByRole("button", { name: "Go" }));
    expect(await screen.findByText("Could not start the game: the game folder is not set or not valid")).toBeInTheDocument();
  });

  it("shows results and dismisses them", async () => {
    const backend = mockBackend(withGame, { ...data, driveSetup: ready, gameStatus: finished });
    renderApp("/drive");
    const results = (await screen.findByRole("heading", { name: "Results" })).closest("section")!;
    // the best lap is also the second row of the lap list
    expect(within(results).getAllByText("1:58.123")).toHaveLength(2);
    expect(within(results).getByText("P2 of 4")).toBeInTheDocument();
    const laps = within(results).getByRole("list", { name: "Laps" });
    expect(within(laps).getAllByRole("listitem")).toHaveLength(2);
    expect(within(laps).getByText("Cut")).toBeInTheDocument();
    await userEvent.click(within(results).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(backend.state.game.phase).toBe("idle"));
    await waitFor(() => expect(screen.queryByRole("heading", { name: "Results" })).not.toBeInTheDocument());
  });

  it("explains a session without results and shows the game log", async () => {
    mockBackend(withGame, {
      ...data,
      driveSetup: ready,
      gameStatus: { phase: "finished", error: null, summary: null, logTail: ["ERROR: car not found"] },
    });
    renderApp("/drive");
    expect(await screen.findByText("No results — the session was not completed")).toBeInTheDocument();
    await userEvent.click(screen.getByText("Game log"));
    expect(screen.getByText("ERROR: car not found")).toBeVisible();
  });

  it("shows failures", async () => {
    mockBackend(withGame, {
      ...data,
      driveSetup: ready,
      gameStatus: { phase: "failed", error: "Steam did not start in time", summary: null, logTail: [] },
    });
    renderApp("/drive");
    expect(await screen.findByText("Could not start the game: Steam did not start in time")).toBeInTheDocument();
  });

  it("lists and restores recent setups", async () => {
    const restored: DriveSetup = { ...defaultDriveSetup, carId: "ks_porsche_911_gt3_r", trackId: "spa", mode: "hotlap" };
    const backend = mockBackend(withGame, {
      ...data,
      recentSetups: [{ setup: restored, carName: "Porsche 911 GT3 R", trackName: "Spa-Francorchamps", lastUsed: 100, bestLapMs: 139000 }],
    });
    renderApp("/drive");
    const recent = (await screen.findByRole("heading", { name: "Recent setups" })).closest("section")!;
    expect(within(recent).getByText("Porsche 911 GT3 R · Spa-Francorchamps")).toBeInTheDocument();
    expect(within(recent).getByText("2:19.000")).toBeInTheDocument();
    await userEvent.click(within(recent).getByRole("button", { name: "Restore Porsche 911 GT3 R on Spa-Francorchamps" }));
    await waitFor(() => expect(backend.state.driveSetup).toEqual(restored));
    expect(await screen.findByRole("radio", { name: "Hotlap" })).toBeChecked();
  });

  it("says when there are no sessions", async () => {
    mockBackend(withGame, data);
    renderApp("/drive");
    expect(await screen.findByText("No sessions yet")).toBeInTheDocument();
  });
});
