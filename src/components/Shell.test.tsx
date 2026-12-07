import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { mockBackend } from "../test/backend";
import { renderApp } from "../test/render";

describe("Shell", () => {
  it("redirects / to Drive and shows all navigation items", async () => {
    mockBackend();
    renderApp("/");
    expect(await screen.findByRole("heading", { name: "Where is Assetto Corsa installed?" })).toBeInTheDocument();
    for (const name of ["Drive", "Library", "Online", "Mods", "Settings"]) {
      expect(screen.getByRole("link", { name })).toBeInTheDocument();
    }
    expect(screen.getByText("Ready")).toBeInTheDocument();
  });

  it("navigates between pages from the sidebar", async () => {
    mockBackend();
    renderApp();
    await userEvent.click(await screen.findByRole("link", { name: "Library" }));
    expect(await screen.findByRole("heading", { name: "Where is Assetto Corsa installed?" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Library" })).toHaveAttribute("aria-current", "page");
  });

  it("applies the dark theme by default and light when saved", async () => {
    mockBackend();
    const first = renderApp();
    await waitFor(() => expect(document.documentElement).toHaveClass("dark"));
    first.unmount();

    mockBackend({ language: null, theme: "light" });
    renderApp();
    await screen.findByRole("heading", { name: "Where is Assetto Corsa installed?" });
    await waitFor(() => expect(document.documentElement).not.toHaveClass("dark"));
  });

  it("uses the saved language", async () => {
    mockBackend({ language: "uk", theme: "dark" });
    renderApp();
    expect(await screen.findByRole("link", { name: "Бібліотека" })).toBeInTheDocument();
  });

  it("follows the OS language when none is saved", async () => {
    vi.spyOn(navigator, "languages", "get").mockReturnValue(["uk-UA"]);
    mockBackend({ language: null, theme: "dark" });
    renderApp();
    expect(await screen.findByRole("link", { name: "Налаштування" })).toBeInTheDocument();
  });
});
