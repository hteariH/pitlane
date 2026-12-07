import { vi } from "vitest";

export const windowMock = { minimize: vi.fn(), toggleMaximize: vi.fn(), close: vi.fn() };
