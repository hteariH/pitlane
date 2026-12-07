import { fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { mockBackend } from "../../test/backend";
import { defaultDriveSetup, sampleCars, sampleTracks, sampleWeathers } from "../../test/fixtures";
import { renderApp } from "../../test/render";

const withGame = { acRoot: "D:\\AC" };
const data = { cars: sampleCars, tracks: sampleTracks, weathers: sampleWeathers };

describe("DrivePage — conditions and assists", () => {
  it("shows mode-specific fields", async () => {
    const backend = mockBackend(withGame, data);
    renderApp("/drive");
    expect(await screen.findByLabelText("Duration, min")).toHaveValue(60);
    expect(screen.queryByLabelText("Laps")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Race" }));
    expect(screen.getByLabelText("Laps")).toHaveValue(5);
    expect(screen.getByLabelText("Opponents")).toHaveValue(7);
    expect(screen.getByLabelText("Grid position")).toHaveValue(8);
    expect(screen.queryByLabelText("Duration, min")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Track day" }));
    expect(screen.getByLabelText("Opponents")).toBeInTheDocument();
    expect(screen.queryByLabelText("Laps")).not.toBeInTheDocument();
    await waitFor(() => expect(backend.state.driveSetup.mode).toBe("trackDay"));
  });

  it("keeps the grid position within the field", async () => {
    const backend = mockBackend(withGame, { ...data, driveSetup: { ...defaultDriveSetup, mode: "race" } });
    renderApp("/drive");
    // Controlled number input: set the whole value at once (clear+type would be reverted between keystrokes).
    fireEvent.change(await screen.findByLabelText("Opponents"), { target: { value: "2" } });
    expect(screen.getByLabelText("Grid position")).toHaveValue(3);
    await waitFor(() => expect(backend.state.driveSetup.race.gridPosition).toBe(3));
  });

  it("edits time, temperature, weather and grip", async () => {
    const backend = mockBackend(withGame, data);
    renderApp("/drive");
    fireEvent.change(await screen.findByLabelText("Time"), { target: { value: "930" } });
    expect(screen.getByText("15:30")).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Temperature"), { target: { value: "18" } });
    expect(screen.getByText("18 °C")).toBeInTheDocument();
    await userEvent.selectOptions(screen.getByLabelText("Weather"), "Heavy Clouds");
    await userEvent.selectOptions(screen.getByLabelText("Track grip"), "Green");
    await waitFor(() =>
      expect(backend.state.driveSetup.conditions).toEqual({ timeMinutes: 930, ambientTemp: 18, weather: "7_heavy_clouds", grip: "green" }),
    );
  });

  it("shows custom assists only for the custom preset", async () => {
    const backend = mockBackend(withGame, data);
    renderApp("/drive");
    expect(await screen.findByRole("radio", { name: "Default" })).toBeChecked();
    expect(screen.queryByLabelText("ABS")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Custom" }));
    await userEvent.selectOptions(screen.getByLabelText("ABS"), "Off");
    await userEvent.click(screen.getByLabelText("Ideal line"));
    fireEvent.change(screen.getByLabelText("Fuel rate"), { target: { value: "200" } });
    expect(screen.getByText("200%")).toBeInTheDocument();
    await waitFor(() => expect(backend.state.driveSetup.assistPreset).toBe("custom"));
    await waitFor(() => expect(backend.state.driveSetup.assists).toMatchObject({ abs: "off", idealLine: true, fuelRate: 200 }));
    await userEvent.click(screen.getByRole("radio", { name: "Pro" }));
    expect(screen.queryByLabelText("ABS")).not.toBeInTheDocument();
  });

  it("starts Custom from the previously active preset", async () => {
    const backend = mockBackend(withGame, data);
    renderApp("/drive");
    await userEvent.click(await screen.findByRole("radio", { name: "Easy" }));
    await userEvent.click(screen.getByRole("radio", { name: "Custom" }));
    expect(screen.getByLabelText("ABS")).toHaveValue("on");
    expect(screen.getByLabelText("Ideal line")).toBeChecked();
    await waitFor(() => expect(backend.state.driveSetup.assists).toMatchObject({ abs: "on", idealLine: true, damage: 0 }));
  });

  it("is translated", async () => {
    mockBackend({ ...withGame, language: "uk" }, data);
    renderApp("/drive");
    expect(await screen.findByRole("radio", { name: "Гаряче коло" })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Профі" })).toBeInTheDocument();
  });
});
