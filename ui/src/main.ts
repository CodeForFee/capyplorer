import { getCurrentWindow } from "@tauri-apps/api/window";
import { mount } from "svelte";
import App from "./App.svelte";
import "./lib/design/tokens.css";
import "./lib/design/glass.css";
import { api } from "./lib/ipc/api";
import { initJobs } from "./lib/state/jobs.svelte";
import { loadSettings } from "./lib/state/settings.svelte";
import { restoreSession } from "./lib/state/tabs.svelte";
import { initUpdater } from "./lib/state/update.svelte";
import { ui } from "./lib/state/ui.svelte";

async function boot() {
  // Everything needed for the first frame, in parallel.
  const [, launch, known, drives] = await Promise.all([loadSettings(), api.launchPath(), api.knownFolders(), api.drives(), initJobs()]);
  ui.known = known;
  ui.drives = drives;
  await restoreSession(launch);
  mount(App, { target: document.getElementById("app")! });
  // Show the window only once something is painted: no white flash.
  requestAnimationFrame(() => getCurrentWindow().show());
  void initUpdater();
}

boot().catch((e) => {
  document.body.textContent = `Capyplorer failed to start: ${e}`;
  void getCurrentWindow().show();
});
