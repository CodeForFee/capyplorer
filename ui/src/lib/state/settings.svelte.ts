import { api } from "../ipc/api";
import { getCurrentWindow } from "@tauri-apps/api/window";

export interface Settings {
  theme: "system" | "light" | "dark";
  backdrop: "mica" | "tabbed" | "acrylic" | "none";
  motion: "full" | "reduced";
  useWindowsAccent: boolean;
  accent: string;
  showHidden: boolean;
  showSystem: boolean;
  foldersFirst: boolean;
  confirmDelete: boolean;
  closeToTray: boolean;
  view: "details" | "grid";
  gridSize: number;
  previewPane: boolean;
  verifyCopies: boolean;
  sidebarWidth: number;
  autoUpdate: boolean;
  language: "system" | "en" | "vi";
}

const defaults: Settings = {
  theme: "system",
  backdrop: "mica",
  motion: "full",
  useWindowsAccent: true,
  accent: "#e0894a",
  showHidden: false,
  showSystem: false,
  foldersFirst: true,
  confirmDelete: false,
  closeToTray: true,
  view: "details",
  gridSize: 112,
  previewPane: false,
  verifyCopies: false,
  sidebarWidth: 232,
  autoUpdate: true,
  language: "system",
};

export const settings = $state<Settings>({ ...defaults });
let windowsAccent: string | null = null;

export async function loadSettings() {
  try {
    const raw = await api.storeGet("settings");
    if (raw) Object.assign(settings, JSON.parse(raw));
  } catch {
    /* first run or corrupt: defaults */
  }
  windowsAccent = await api.accentColor().catch(() => null);
  if ((await api.windowsBuild().catch(() => 22000)) < 22000 && settings.backdrop === "mica") settings.backdrop = "acrylic";
  applySettings();
  // Persist on change (debounced) and re-apply visuals.
  $effect.root(() => {
    let t: ReturnType<typeof setTimeout>;
    $effect(() => {
      const snapshot = JSON.stringify(settings);
      applySettings();
      clearTimeout(t);
      t = setTimeout(() => api.storeSet("settings", snapshot), 400);
    });
  });
}

let lastBackdrop = "";
let lastTheme: string | undefined;
function applyTheme() {
  const d = document.documentElement.dataset;
  if (settings.theme === "system") delete d.theme;
  else d.theme = settings.theme;
}
let themeTimer: ReturnType<typeof setTimeout>;
function applySettings() {
  const d = document.documentElement.dataset;
  if (lastTheme !== undefined && lastTheme !== settings.theme) {
    // Colors cross-fade with CSS transitions: nothing is snapshotted, so open dialogs stay on top.
    document.documentElement.classList.add("theme-anim");
    clearTimeout(themeTimer);
    themeTimer = setTimeout(() => document.documentElement.classList.remove("theme-anim"), 450);
  }
  if (lastTheme !== settings.theme) {
    applyTheme();
    // The window material (Mica) follows the app theme too.
    void getCurrentWindow().setTheme(settings.theme === "system" ? null : settings.theme);
  }
  lastTheme = settings.theme;
  d.motion = settings.motion;
  d.backdrop = settings.backdrop;
  const accent = (settings.useWindowsAccent && windowsAccent) || settings.accent;
  const rgb = hexToRgb(accent);
  const root = document.documentElement.style;
  root.setProperty("--accent", accent);
  root.setProperty("--accent-rgb", rgb.join(" "));
  // Readable text on the accent.
  root.setProperty("--on-accent", rgb[0] * 0.299 + rgb[1] * 0.587 + rgb[2] * 0.114 > 160 ? "#111" : "#fff");
  if (settings.backdrop !== lastBackdrop) {
    lastBackdrop = settings.backdrop;
    void api.setBackdrop(settings.backdrop);
  }
}

function hexToRgb(hex: string): [number, number, number] {
  const h = hex.replace("#", "");
  const n = parseInt(h.length === 3 ? h.replace(/./g, "$&$&") : h, 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}
