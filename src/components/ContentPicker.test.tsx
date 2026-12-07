import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { mockBackend } from "../test/backend";
import { sampleCars, sampleTracks } from "../test/fixtures";
import { ContentPicker } from "./ContentPicker";

function renderPicker(props: Partial<Parameters<typeof ContentPicker>[0]> = {}) {
  const onPick = vi.fn();
  const onClose = vi.fn();
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <ContentPicker kind="car" open selectedKey={null} onPick={onPick} onClose={onClose} {...props} />
    </QueryClientProvider>,
  );
  return { onPick, onClose };
}

describe("ContentPicker", () => {
  it("renders nothing when closed", () => {
    mockBackend({}, { cars: sampleCars });
    renderPicker({ open: false });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("picks a car by click", async () => {
    mockBackend({}, { cars: sampleCars });
    const { onPick } = renderPicker();
    const dialog = await screen.findByRole("dialog", { name: "Choose a car" });
    await userEvent.click(await within(dialog).findByRole("button", { name: "Porsche 911 GT3 R" }));
    expect(onPick).toHaveBeenCalledWith("ks_porsche_911_gt3_r");
  });

  it("searches with the autofocused field and picks with the keyboard", async () => {
    mockBackend({}, { cars: sampleCars });
    const { onPick } = renderPicker();
    await screen.findAllByRole("listitem");
    expect(screen.getByLabelText("Search")).toHaveFocus();
    await userEvent.keyboard("{ArrowDown}{ArrowDown}{Enter}");
    expect(onPick).toHaveBeenCalledWith(sampleCars[1].summary.id);
    await userEvent.type(screen.getByLabelText("Search"), "formula");
    await waitFor(() => expect(screen.getAllByRole("listitem")).toHaveLength(1));
    await userEvent.keyboard("{Enter}");
    expect(onPick).toHaveBeenLastCalledWith("rss_formula_hybrid");
  });

  it("closes with Escape and the close button", async () => {
    mockBackend({}, { cars: sampleCars });
    const { onClose } = renderPicker();
    await screen.findByRole("dialog");
    await userEvent.keyboard("{Escape}");
    await userEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(onClose).toHaveBeenCalledTimes(2);
  });

  it("leaves left/right to the search field", async () => {
    mockBackend({}, { cars: sampleCars });
    const { onPick } = renderPicker();
    await screen.findAllByRole("listitem");
    await userEvent.type(screen.getByLabelText("Search"), "ks");
    await waitFor(() => expect(screen.getAllByRole("listitem")).toHaveLength(2));
    await userEvent.keyboard("{ArrowDown}{ArrowDown}{ArrowLeft}{Enter}");
    expect(onPick).toHaveBeenCalledWith(sampleCars[1].summary.id);
  });

  it("does not close on Escape while a select has focus", async () => {
    mockBackend({}, { cars: sampleCars });
    const { onClose } = renderPicker();
    await screen.findAllByRole("listitem");
    screen.getByLabelText("Brand").focus();
    await userEvent.keyboard("{Escape}");
    expect(onClose).not.toHaveBeenCalled();
  });

  it("lists track layouts and returns their keys", async () => {
    mockBackend({}, { tracks: sampleTracks });
    const { onPick } = renderPicker({ kind: "track" });
    const dialog = await screen.findByRole("dialog", { name: "Choose a track" });
    expect(within(dialog).queryByRole("button", { name: "Rescan" })).not.toBeInTheDocument();
    await userEvent.click(await within(dialog).findByRole("button", { name: "Nordschleife - Endurance" }));
    expect(onPick).toHaveBeenCalledWith("ks_nordschleife/endurance");
  });
});
