import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { mockBackend } from "../../test/backend";
import { sampleCars, sampleTracks } from "../../test/fixtures";
import { renderApp } from "../../test/render";

const withGame = { acRoot: "D:\\AC" };
const data = { cars: sampleCars, tracks: sampleTracks };

describe("LibraryPage", () => {
  it("asks for the game folder when none is set", async () => {
    mockBackend({}, data);
    renderApp("/library");
    expect(await screen.findByRole("heading", { name: "Where is Assetto Corsa installed?" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Detect automatically" })).toBeInTheDocument();
  });

  it("lists cars with thumbnails and a count", async () => {
    mockBackend(withGame, data);
    renderApp("/library");
    const list = await screen.findByRole("list", { name: "Cars" });
    expect(await within(list).findAllByRole("listitem")).toHaveLength(3);
    expect(screen.getByText("Items: 3")).toBeInTheDocument();
    const img = list.querySelector("img");
    expect(img?.getAttribute("src")).toMatch(/^http:\/\/thumb\.localhost\//);
  });

  it("filters by search text", async () => {
    mockBackend(withGame, data);
    renderApp("/library");
    await screen.findByRole("list", { name: "Cars" });
    await userEvent.type(screen.getByLabelText("Search"), "porsche");
    const cars = screen.getByRole("list", { name: "Cars" });
    await waitFor(() => expect(within(cars).getAllByRole("listitem")).toHaveLength(1));
    await userEvent.clear(screen.getByLabelText("Search"));
    await userEvent.type(screen.getByLabelText("Search"), "zzz");
    expect(await screen.findByText("Nothing found")).toBeInTheDocument();
  });

  it("shows car details and toggles favourite", async () => {
    const backend = mockBackend(withGame, data);
    renderApp("/library");
    expect(await screen.findByText("Select an item to see details")).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: "Porsche 911 GT3 R" }));
    expect(await screen.findByRole("heading", { name: "Porsche 911 GT3 R" })).toBeInTheDocument();
    const skins = screen.getByRole("heading", { name: "Skins" }).parentElement!;
    expect(within(skins).getByText("07_yellow")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Add to favourites" }));
    await waitFor(() => expect(backend.state.favourites.car.has("ks_porsche_911_gt3_r")).toBe(true));
    expect(await screen.findByRole("button", { name: "Remove from favourites" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Favourites" }));
    await waitFor(() =>
      expect(within(screen.getByRole("list", { name: "Cars" })).getAllByRole("listitem")).toHaveLength(1),
    );
  });

  it("opens the item folder", async () => {
    mockBackend(withGame, data);
    renderApp("/library");
    await userEvent.click(await screen.findByRole("button", { name: "Mazda MX-5 Cup" }));
    await userEvent.click(await screen.findByRole("button", { name: "Open folder" }));
    expect(revealItemInDir).toHaveBeenCalledWith("D:\\AC\\content\\cars\\ks_mazda_mx5_cup");
  });

  it("says so when the folder cannot be opened", async () => {
    vi.mocked(revealItemInDir).mockRejectedValueOnce(new Error("no explorer"));
    mockBackend(withGame, data);
    renderApp("/library");
    await userEvent.click(await screen.findByRole("button", { name: "Mazda MX-5 Cup" }));
    await userEvent.click(await screen.findByRole("button", { name: "Open folder" }));
    expect(await screen.findByText("Could not open the folder")).toBeInTheDocument();
  });

  it("switches to tracks and shows track details", async () => {
    mockBackend(withGame, data);
    renderApp("/library");
    await userEvent.click(await screen.findByRole("tab", { name: "Tracks" }));
    expect(screen.getByRole("tab", { name: "Tracks" })).toHaveAttribute("aria-selected", "true");
    const list = await screen.findByRole("list", { name: "Tracks" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(2);
    expect(screen.getByLabelText("Country")).toBeInTheDocument();
    await userEvent.click(within(list).getByRole("button", { name: "Nordschleife - Endurance" }));
    expect(await screen.findByRole("heading", { name: "Nordschleife - Endurance" })).toBeInTheDocument();
    expect(screen.getByText("40")).toBeInTheDocument();
  });

  it("describes favourite and problem state on the card", async () => {
    const cars = sampleCars.map((c, i) =>
      i === 0 ? { ...c, summary: { ...c.summary, hasProblem: true } } : c,
    );
    mockBackend(withGame, { cars, tracks: sampleTracks });
    renderApp("/library");
    const card = await screen.findByRole("button", { name: "Mazda MX-5 Cup" });
    expect(card).toHaveAccessibleDescription("Broken or missing data files");
    expect(screen.getByRole("button", { name: "Porsche 911 GT3 R" })).not.toHaveAccessibleDescription();
  });

  it("rescans on demand", async () => {
    const backend = mockBackend(withGame, data);
    renderApp("/library");
    await userEvent.click(await screen.findByRole("button", { name: "Rescan" }));
    await waitFor(() => expect(backend.state.scansStarted).toBe(1));
  });

  it("offers no Disable or Delete for Kunos content", async () => {
    mockBackend(withGame, data);
    renderApp("/library");
    await userEvent.click(await screen.findByRole("button", { name: "Mazda MX-5 Cup" }));
    expect(await screen.findByRole("heading", { name: "Mazda MX-5 Cup" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Disable" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Delete" })).not.toBeInTheDocument();
  });

  it("disables a mod car and clears the selection", async () => {
    const backend = mockBackend(withGame, data);
    renderApp("/library");
    await userEvent.click(await screen.findByRole("button", { name: "Formula Hybrid" }));
    await userEvent.click(await screen.findByRole("button", { name: "Disable" }));
    await waitFor(() => expect(backend.state.disabled).toEqual([{ kind: "car", id: "rss_formula_hybrid", name: "Formula Hybrid" }]));
    expect(await screen.findByText("Select an item to see details")).toBeInTheDocument();
    await waitFor(() =>
      expect(within(screen.getByRole("list", { name: "Cars" })).getAllByRole("listitem")).toHaveLength(2),
    );
  });

  it("deletes a mod car after confirmation", async () => {
    const backend = mockBackend(withGame, data);
    renderApp("/library");
    await userEvent.click(await screen.findByRole("button", { name: "Formula Hybrid" }));
    await userEvent.click(await screen.findByRole("button", { name: "Delete" }));
    const dialog = screen.getByRole("alertdialog", { name: "Delete Formula Hybrid?" });
    expect(dialog).toHaveAccessibleDescription("Formula Hybrid will be moved to the Recycle Bin. You can restore it from there.");
    expect(within(dialog).getByRole("button", { name: "Cancel" })).toHaveFocus();
    await userEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(backend.state.deleted).toEqual([{ kind: "car", id: "rss_formula_hybrid", disabled: false }]));
    expect(await screen.findByText("Select an item to see details")).toBeInTheDocument();
    await waitFor(() =>
      expect(within(screen.getByRole("list", { name: "Cars" })).getAllByRole("listitem")).toHaveLength(2),
    );
  });

  it("blocks Disable and Delete while the game is running", async () => {
    mockBackend(withGame, { ...data, gameStatus: { phase: "running", error: null, summary: null, logTail: [] } });
    renderApp("/library");
    await userEvent.click(await screen.findByRole("button", { name: "Formula Hybrid" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Disable" })).toBeDisabled());
    expect(screen.getByRole("button", { name: "Delete" })).toBeDisabled();
    expect(screen.getByText("Close Assetto Corsa to change cars or tracks.")).toBeInTheDocument();
  });

  it("shows why a mod could not be disabled", async () => {
    mockBackend(withGame, { ...data, contentError: "cannot write to D:\\AC\\content\\cars" });
    renderApp("/library");
    await userEvent.click(await screen.findByRole("button", { name: "Formula Hybrid" }));
    await userEvent.click(await screen.findByRole("button", { name: "Disable" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("cannot write to D:\\AC\\content\\cars");
    expect(screen.getByRole("heading", { name: "Formula Hybrid" })).toBeInTheDocument();

    // Switching items resets the error alert and any unsaved tag draft.
    await userEvent.type(screen.getByLabelText("New tag"), "unsaved");
    await userEvent.click(screen.getByRole("button", { name: "Porsche 911 GT3 R" }));
    expect(await screen.findByRole("heading", { name: "Porsche 911 GT3 R" })).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByLabelText("New tag")).toHaveValue("");
  });

  it("adds and removes my tags and filters by them", async () => {
    const backend = mockBackend(withGame, data);
    renderApp("/library");
    await userEvent.click(await screen.findByRole("button", { name: "Porsche 911 GT3 R" }));
    expect(screen.queryByLabelText("My tag")).not.toBeInTheDocument();
    const add = await screen.findByRole("button", { name: "Add tag" });
    expect(add).toBeDisabled();
    await userEvent.type(screen.getByLabelText("New tag"), "  league  ");
    await userEvent.click(add);
    await waitFor(() => expect(backend.state.userTags).toEqual({ "car:ks_porsche_911_gt3_r": ["league"] }));
    const mine = await screen.findByRole("list", { name: "My tags" });
    expect(within(mine).getByText("league")).toBeInTheDocument();
    expect(screen.getByLabelText("New tag")).toHaveValue("");

    await userEvent.selectOptions(await screen.findByLabelText("My tag"), "league");
    await waitFor(() =>
      expect(within(screen.getByRole("list", { name: "Cars" })).getAllByRole("listitem")).toHaveLength(1),
    );

    await userEvent.click(screen.getByRole("button", { name: "Remove tag league" }));
    await waitFor(() => expect(backend.state.userTags).toEqual({ "car:ks_porsche_911_gt3_r": [] }));
    await waitFor(() => expect(screen.queryByRole("list", { name: "My tags" })).not.toBeInTheDocument());
    // the filter stays visible and clearable although no item has the tag any more
    const filter = await screen.findByLabelText("My tag");
    expect(filter).toHaveValue("league");
    await userEvent.selectOptions(filter, "Any");
    await waitFor(() =>
      expect(within(screen.getByRole("list", { name: "Cars" })).getAllByRole("listitem")).toHaveLength(3),
    );
  });

  it("tags track layouts by track key", async () => {
    const backend = mockBackend(withGame, data);
    renderApp("/library");
    await userEvent.click(await screen.findByRole("tab", { name: "Tracks" }));
    await userEvent.click(await screen.findByRole("button", { name: "Nordschleife - Endurance" }));
    await userEvent.type(await screen.findByLabelText("New tag"), "24h");
    await userEvent.click(screen.getByRole("button", { name: "Add tag" }));
    await waitFor(() => expect(backend.state.userTags).toEqual({ "track:ks_nordschleife/endurance": ["24h"] }));
  });

  it("is translated to Ukrainian", async () => {
    mockBackend({ ...withGame, language: "uk" }, data);
    renderApp("/library");
    expect(await screen.findByRole("tab", { name: "Автомобілі" })).toBeInTheDocument();
    expect(await screen.findByText("Елементів: 3")).toBeInTheDocument();
  });
});
