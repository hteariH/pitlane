import { describe, expect, it } from "vitest";
import { mockBackend } from "../test/backend";
import { api, ApiError, unwrap } from "./api";

describe("unwrap", () => {
  it("returns data for ok results", () => {
    expect(unwrap({ status: "ok", data: 5 })).toBe(5);
  });

  it("throws ApiError with kind and message for errors", () => {
    const run = () => unwrap({ status: "error", error: { kind: "Db", message: "locked" } });
    expect(run).toThrow(ApiError);
    expect(run).toThrow("Db: locked");
  });

  it("shows Game errors without a kind prefix", () => {
    const run = () => unwrap({ status: "error", error: { kind: "Game", message: "Assetto Corsa is already running" } });
    expect(run).toThrow(new ApiError({ kind: "Game", message: "Assetto Corsa is already running" }));
    try {
      run();
    } catch (e) {
      expect((e as Error).message).toBe("Assetto Corsa is already running");
    }
  });

  it("shows Mod errors without a kind prefix", () => {
    const run = () => unwrap({ status: "error", error: { kind: "Mod", message: "another mod operation is running" } });
    expect(run).toThrow(ApiError);
    try {
      run();
    } catch (e) {
      expect((e as Error).message).toBe("another mod operation is running");
    }
  });

  it("shows Online errors without a kind prefix", () => {
    const run = () => unwrap({ status: "error", error: { kind: "Online", message: "invalid host: bad host" } });
    expect(run).toThrow(ApiError);
    try {
      run();
    } catch (e) {
      expect((e as Error).message).toBe("invalid host: bad host");
    }
  });

  it("shows Csp errors without a kind prefix", () => {
    const run = () => unwrap({ status: "error", error: { kind: "Csp", message: "close Assetto Corsa before changing Custom Shaders Patch" } });
    expect(run).toThrow(ApiError);
    try {
      run();
    } catch (e) {
      expect((e as Error).message).toBe("close Assetto Corsa before changing Custom Shaders Patch");
    }
  });

  it("throws ApiError for unit error kinds", () => {
    expect(() => unwrap({ status: "error", error: { kind: "Poisoned" } })).toThrow("Poisoned");
  });
});

describe("unwrap with non-AppError rejections", () => {
  it("handles plain string rejections", () => {
    const run = () => unwrap({ status: "error", error: "command foo not found" } as never);
    expect(run).toThrow(ApiError);
    expect(run).toThrow("command foo not found");
  });
});

describe("api", () => {
  it("round-trips settings through the backend", async () => {
    const backend = mockBackend();
    await api.setSettings({ language: "uk", theme: "light", acRoot: null, onboardingCompleted: false, lobbyUrl: null });
    expect(backend.state.settings).toEqual({ language: "uk", theme: "light", acRoot: null, onboardingCompleted: false, lobbyUrl: null });
    expect(await api.getSettings()).toEqual({ language: "uk", theme: "light", acRoot: null, onboardingCompleted: false, lobbyUrl: null });
  });
});
