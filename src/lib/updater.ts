// Auto-update from GitHub Releases (Tauri updater plugin).
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";

/** The available update (or null), or `failed` when the check didn't work. */
export async function checkForUpdate(): Promise<Update | null | "failed"> {
  try {
    return await check();
  } catch (e) {
    // Never interrupt the user over a failed background check.
    console.warn("Update check failed:", e);
    return "failed";
  }
}

export async function installUpdate(update: Update, onProgress?: (pct: number) => void) {
  let total = 0;
  let received = 0;
  await update.downloadAndInstall((event) => {
    if (event.event === "Started") total = event.data.contentLength ?? 0;
    if (event.event === "Progress") {
      received += event.data.chunkLength;
      if (total > 0) onProgress?.(Math.round((received / total) * 100));
    }
  });
  await relaunch();
}
