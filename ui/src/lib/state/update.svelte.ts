import { t } from "../i18n.svelte";
// In-app updates from GitHub Releases. The release workflow publishes a signed
// installer plus latest.json; the updater verifies the signature before installing.

import { getVersion } from "@tauri-apps/api/app";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { settings } from "./settings.svelte";
import { toast } from "./ui.svelte";

export const updater = $state({
  version: "",
  state: "idle" as "idle" | "checking" | "available" | "downloading" | "installing" | "uptodate" | "error",
  next: null as null | { version: string; notes: string; date: string | null },
  progress: 0,
  error: "",
});

let pending: Update | null = null;

export async function initUpdater() {
  updater.version = await getVersion().catch(() => "");
  // Check quietly a little after startup, so it never competes with the first paint.
  if (settings.autoUpdate) setTimeout(() => void checkForUpdates(true), 8000);
}

export async function checkForUpdates(silent = false) {
  if (updater.state === "checking" || updater.state === "downloading" || updater.state === "installing") return;
  updater.state = "checking";
  updater.error = "";
  try {
    pending = await check();
    if (!pending) {
      updater.state = "uptodate";
      if (!silent) toast(t("You're on the latest version"), { kind: "ok", ttl: 2500 });
      return;
    }
    updater.next = { version: pending.version, notes: pending.body ?? "", date: pending.date ?? null };
    updater.state = "available";
    toast(t("Capyplorer {v} is available", { v: pending.version }), { ttl: 12000, action: { label: t("Update"), run: () => void installUpdate() } });
  } catch (e) {
    updater.state = "error";
    updater.error = String(e);
    if (!silent) toast(`${t("Couldn't check for updates:")} ${e}`, { kind: "error" });
  }
}

/** Download (with progress), install, and restart into the new version. */
export async function installUpdate() {
  if (!pending) return;
  let total = 0;
  let got = 0;
  updater.state = "downloading";
  updater.progress = 0;
  try {
    await pending.downloadAndInstall((e) => {
      if (e.event === "Started") total = e.data.contentLength ?? 0;
      else if (e.event === "Progress") {
        got += e.data.chunkLength;
        updater.progress = total ? got / total : 0;
      } else if (e.event === "Finished") updater.state = "installing";
    });
    await relaunch();
  } catch (e) {
    updater.state = "error";
    updater.error = String(e);
    toast(`${t("Update failed:")} ${e}`, { kind: "error", ttl: 8000 });
  }
}
