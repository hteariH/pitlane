import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { mockBackend } from "../test/backend";
import { renderApp } from "../test/render";
import { windowMock } from "../test/windowMock";

describe("TitleBar", () => {
  it("drives the native window from its buttons", async () => {
    mockBackend();
    renderApp();
    await userEvent.click(await screen.findByRole("button", { name: "Minimize" }));
    await userEvent.click(screen.getByRole("button", { name: "Maximize" }));
    await userEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(windowMock.minimize).toHaveBeenCalledOnce();
    expect(windowMock.toggleMaximize).toHaveBeenCalledOnce();
    expect(windowMock.close).toHaveBeenCalledOnce();
  });
});
