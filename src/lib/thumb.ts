import { convertFileSrc } from "@tauri-apps/api/core";

export function thumbUrl(key?: string | null): string | null {
  return key ? convertFileSrc(key, "thumb") : null;
}
