import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { mockBackend } from "../../test/backend";
import { defaultDriveSetup, sampleCars, sampleTracks, sampleWeathers } from "../../test/fixtures";
import { renderApp } from "../../test/render";

const withGame = { acRoot: "D:\\AC" };
const data = { cars: sampleCars, tracks: sampleTracks, weathers: sampleWeathers };

describe("DrivePage — car and track", () => {
  it("asks for the game folder first", async () => {
    mockBackend({}, data);
    renderApp("/drive");
    expect(await screen.findByRole("heading", { name: "Where is Assetto Corsa installed?" })).toBeInTheDocument();
  });

  it("shows onboarding for an auto-detected folder until the user confirms it", async () => {
    const backend = mockBackend({ acRoot: "D:\\AC", onboardingCompleted: false }, data);
    renderApp("/drive");
    expect(await screen.findByRole("heading", { name: "Where is Assetto Corsa installed?" })).toBeInTheDocument();
    const next = screen.getByRole("button", { name: /Continue/ });
    await waitFor(() => expect(next).toBeEnabled());
    await userEvent.click(next);
    expect(await screen.findByRole("button", { name: "Choose a car" })).toBeInTheDocument();
    expect(backend.state.settings.onboardingCompleted).toBe(true);
  });

  it("starts with empty car and track cards", async () => {
    mockBackend(withGame, data);
    renderApp("/drive");
    expect(await screen.findByRole("button", { name: "Choose a car" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Choose a track" })).toBeInTheDocument();
  });

  it("picks a car in the picker and saves it", async () => {
    const backend = mockBackend(withGame, data);
    renderApp("/drive");
    await userEvent.click(await screen.findByRole("button", { name: "Choose a car" }));
    const dialog = await screen.findByRole("dialog", { name: "Choose a car" });
    await userEvent.click(await within(dialog).findByRole("button", { name: "Porsche 911 GT3 R" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(await screen.findByText("Porsche 911 GT3 R")).toBeInTheDocument();
    expect(await screen.findByText("01_white · Skin 1 of 2")).toBeInTheDocument();
    await waitFor(() => expect(backend.state.driveSetup.carId).toBe("ks_porsche_911_gt3_r"));
  });

  it("cycles skins with the arrows", async () => {
    const backend = mockBackend(withGame, { ...data, driveSetup: { ...defaultDriveSetup, carId: "ks_porsche_911_gt3_r" } });
    renderApp("/drive");
    await userEvent.click(await screen.findByRole("button", { name: "Next skin" }));
    expect(await screen.findByText("07_yellow · Skin 2 of 2")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Next skin" }));
    expect(await screen.findByText("01_white · Skin 1 of 2")).toBeInTheDocument();
    await waitFor(() => expect(backend.state.driveSetup.skinId).toBe("01_white"));
  });

  it("has no skin arrows for a single skin", async () => {
    mockBackend(withGame, { ...data, driveSetup: { ...defaultDriveSetup, carId: "ks_mazda_mx5_cup" } });
    renderApp("/drive");
    expect(await screen.findByText("Mazda MX-5 Cup")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Next skin" })).not.toBeInTheDocument();
  });

  it("picks a track layout", async () => {
    const backend = mockBackend(withGame, data);
    renderApp("/drive");
    await userEvent.click(await screen.findByRole("button", { name: "Choose a track" }));
    const dialog = await screen.findByRole("dialog", { name: "Choose a track" });
    await userEvent.click(await within(dialog).findByRole("button", { name: "Nordschleife - Endurance" }));
    expect(await screen.findByText("Nordschleife - Endurance")).toBeInTheDocument();
    expect(screen.getByText("Germany · 7004m · 40 pit boxes")).toBeInTheDocument();
    await waitFor(() => expect(backend.state.driveSetup.trackId).toBe("ks_nordschleife"));
    expect(backend.state.driveSetup.layout).toBe("endurance");
  });

  it("is translated", async () => {
    mockBackend({ ...withGame, language: "uk" }, data);
    renderApp("/drive");
    expect(await screen.findByRole("button", { name: "Виберіть автомобіль" })).toBeInTheDocument();
  });
});
