import { t } from "./i18n.svelte";
// Every user-facing command lives here once, and is reused by the keyboard,
// context menus and the command palette.

import * as I from "@lucide/svelte";
import { save } from "@tauri-apps/plugin-dialog";
import type { Component } from "svelte";
import ConvertDialog from "../features/dialogs/ConvertDialog.svelte";
import RenameDialog from "../features/dialogs/RenameDialog.svelte";
import SettingsDialog from "../features/dialogs/SettingsDialog.svelte";
import InfoDialog from "../features/dialogs/InfoDialog.svelte";
import { api, thumbUrl } from "./ipc/api";
import { viewTransition } from "./motion/motion";
import type { Item } from "./ipc/types";
import { HOME, TRASH, baseName, isUnder, join, loc, parent, parse } from "./paths";
import { redo, runTask, submit, undo } from "./state/jobs.svelte";
import { settings } from "./state/settings.svelte";
import { activePane, activeTab, closeTab, newTab, tabs, type Pane } from "./state/tabs.svelte";
import { confirm, errorToast, openDialog, openMenu, prompt, toast, ui, type MenuItem } from "./state/ui.svelte";
import { kindOf } from "./format";

export interface Action {
  id: string;
  label: string;
  icon?: Component<{ size?: number }>;
  keys?: string;
  /** Hidden from the palette when false. */
  when?: () => boolean;
  run: () => unknown;
}

const pane = () => activePane();
const sel = (): Item[] => pane().selectedItems;
const selPaths = () => sel().map((i) => i.path);
const hasSel = () => sel().length > 0;
const inFolder = () => pane().folder !== null;
const isArchive = (n: string) => /\.(zip|7z|tar|tgz|tar\.gz|tar\.zst|tzst|cbz)$/i.test(n);

/** The folder new things go into: the current folder, or for search views nothing. */
const here = () => pane().folder;

export async function openItem(item: Item, newTabToo = false) {
  if (item.isDir) {
    if (newTabToo) newTab(item.path, false);
    else pane().navigate(item.path);
  } else if (isArchive(item.name)) {
    ui.quickLook = true; // archives open in Quick Look's browser; Enter again extracts
  } else {
    void api.open(item.path).catch(errorToast);
  }
}

export function openSelection(newTabToo = false) {
  const items = sel();
  if (items.length === 1) return openItem(items[0], newTabToo);
  for (const i of items) if (i.isDir) newTab(i.path, false);
  else void api.open(i.path);
}

export async function copySel(cut: boolean) {
  const paths = selPaths();
  if (!paths.length) return;
  await api.clipboardSet(paths, cut).catch(errorToast);
  ui.cut = cut ? new Set(paths) : new Set();
  toast(t(cut ? "Cut {n} item(s)" : "Copied {n} item(s)", { n: paths.length }), { ttl: 1800 });
}

export async function paste(dest = here()) {
  if (!dest) return toast(t("Open a folder to paste into"));
  const clip = await api.clipboardGet().catch(() => null);
  if (!clip?.paths.length) return toast(t("Nothing to paste"));
  await submit({ kind: clip.cut ? "move" : "copy", sources: clip.paths, dest });
  if (clip.cut) {
    ui.cut = new Set();
    await api.clipboardSet([], false).catch(() => {});
  }
}

export async function deleteSel(permanent = false) {
  if (parse(pane().location).kind === "trash") return;
  const paths = selPaths();
  if (!paths.length) return;
  const what = paths.length === 1 ? `"${baseName(paths[0])}"` : t("{n} items", { n: paths.length });
  if (permanent) {
    const ok = await confirm({ title: t("Permanently delete {what}?", { what }), body: t("This skips the Recycle Bin and cannot be undone."), ok: t("Delete permanently"), danger: true });
    if (!ok) return;
  } else if (settings.confirmDelete) {
    const ok = await confirm({ title: t("Move {what} to the Recycle Bin?", { what }), ok: t("Delete") });
    if (!ok) return;
  }
  // Keep the cursor near where the deleted items were.
  const vis = pane().visible;
  const idx = vis.findIndex((i) => i.path === paths[0]);
  const next = vis.slice(idx).find((i) => !paths.includes(i.path)) ?? vis.slice(0, idx).reverse().find((i) => !paths.includes(i.path));
  await submit({ kind: permanent ? "deletePermanent" : "delete", sources: paths });
  if (next) pane().select(next.path);
}

export function startRename() {
  const items = sel();
  if (items.length > 1) return openDialog(RenameDialog, { items, dir: here() ?? parent(items[0].path) ?? "" });
  if (items.length === 1) pane().renaming = items[0].path;
}

export async function commitRename(item: Item, name: string) {
  pane().renaming = null;
  if (!name || name === item.name) return;
  try {
    const to = await api.rename(item.path, name);
    const p = pane();
    await p.refresh();
    p.select(to);
  } catch (e) {
    errorToast(e);
  }
}

export async function newFolder() {
  const d = here();
  if (!d) return;
  try {
    const p = await api.createNew(d, "New folder", true);
    const pn = pane();
    await pn.refresh();
    pn.select(p);
    pn.renaming = p;
  } catch (e) {
    errorToast(e);
  }
}

export async function newFile() {
  const d = here();
  if (!d) return;
  const name = await prompt({ title: t("New file"), value: t("New file") + ".txt", ok: t("Create"), selectStem: true });
  if (!name) return;
  try {
    const p = await api.createNew(d, name, false);
    const pn = pane();
    await pn.refresh();
    pn.select(p);
  } catch (e) {
    errorToast(e);
  }
}

export async function copyPaths() {
  const text = selPaths().join("\r\n") || pane().folder || "";
  await navigator.clipboard.writeText(text);
  toast(t("Path copied"), { ttl: 1500 });
}

export async function compressSel(format: "zip" | "7z" | "tar.zst" = "zip") {
  const items = sel();
  const d = here() ?? (items[0] && parent(items[0].path));
  if (!items.length || !d) return;
  const base = items.length === 1 ? items[0].name.replace(/\.[^.]+$/, "") || items[0].name : baseName(d);
  const out = await save({ defaultPath: join(d, `${base}.${format}`), filters: [{ name: format, extensions: [format === "tar.zst" ? "zst" : format] }] });
  if (out) runTask(t("Compress to {name}", { name: baseName(out) }), () => api.compress(items.map((i) => i.path), out, format));
}

export function extractSel() {
  for (const i of sel().filter((i) => isArchive(i.name))) runTask(t("Extract {name}", { name: i.name }), () => api.extract(i.path));
}

export async function bookmarkHere(path = pane().folder) {
  if (!path) return;
  await api.bookmarkAdd(path, baseName(path));
  bookmarksVersion.n++;
  toast(t("Pinned {name}", { name: baseName(path) }), { ttl: 1500 });
}
export const bookmarksVersion = $state({ n: 0 });

/**
 * Files dropped (from Explorer or from our own drag) onto `dest`.
 * Ctrl copies, Shift moves, otherwise Explorer's rule: same drive moves, other drive copies.
 */
export async function dropFiles(paths: string[], dest: string) {
  if (!paths.length || !dest) return;
  if (paths.some((p) => p.toLowerCase() === dest.toLowerCase() || isUnder(dest, p))) return;
  const m = await api.modifiers();
  let move = m.shift || (!m.ctrl && (await api.sameVolume(paths[0], dest)));
  if (move && paths.every((p) => (parent(p) ?? "").toLowerCase() === dest.toLowerCase().replace(/\\+$/, ""))) return; // no-op
  await submit({ kind: move ? "move" : "copy", sources: paths, dest });
}

export function showConvert() {
  const items = sel().filter((i) => !i.isDir);
  if (items.length) openDialog(ConvertDialog, { items });
}

export function showInfo() {
  const items = sel();
  if (items.length) openDialog(InfoDialog, { items });
}

// ---- action registry ----
export const actions: Action[] = [
  { id: "open", label: "Open", icon: I.ExternalLink, keys: "Enter", when: hasSel, run: () => openSelection() },
  { id: "open-tab", label: "Open in new tab", icon: I.SquarePlus, keys: "Ctrl+Enter", when: () => sel().some((i) => i.isDir), run: () => openSelection(true) },
  { id: "quicklook", label: "Quick Look", icon: I.Eye, keys: "Space", when: hasSel, run: () => (ui.quickLook = !ui.quickLook) },
  { id: "back", label: "Back", icon: I.ArrowLeft, keys: "Alt+Left", run: () => pane().back() },
  { id: "forward", label: "Forward", icon: I.ArrowRight, keys: "Alt+Right", run: () => pane().forward() },
  { id: "up", label: "Up one level", icon: I.ArrowUp, keys: "Alt+Up", when: inFolder, run: () => pane().up() },
  { id: "refresh", label: "Refresh", icon: I.RotateCw, keys: "F5", run: () => pane().refresh() },
  { id: "home", label: "Go to Home", icon: I.House, run: () => pane().navigate(HOME) },
  { id: "address", label: "Edit address", icon: I.TextCursorInput, keys: "Ctrl+L", run: () => window.dispatchEvent(new CustomEvent("cp:address")) },
  { id: "find", label: "Search in this folder", icon: I.Search, keys: "Ctrl+F", run: () => window.dispatchEvent(new CustomEvent("cp:find")) },
  { id: "search-everywhere", label: "Search everywhere", icon: I.Globe, keys: "Ctrl+Shift+F", run: () => (ui.palette = { mode: "search", query: "" }) },
  { id: "palette", label: "Command palette", icon: I.Command, keys: "Ctrl+K", run: () => (ui.palette = { mode: "commands", query: "" }) },

  { id: "copy", label: "Copy", icon: I.Copy, keys: "Ctrl+C", when: hasSel, run: () => copySel(false) },
  { id: "cut", label: "Cut", icon: I.Scissors, keys: "Ctrl+X", when: hasSel, run: () => copySel(true) },
  { id: "paste", label: "Paste", icon: I.ClipboardPaste, keys: "Ctrl+V", when: inFolder, run: () => paste() },
  { id: "rename", label: "Rename", icon: I.PencilLine, keys: "F2", when: hasSel, run: startRename },
  { id: "delete", label: "Delete", icon: I.Trash2, keys: "Del", when: hasSel, run: () => deleteSel(false) },
  { id: "delete-perm", label: "Delete permanently", icon: I.Flame, keys: "Shift+Del", when: hasSel, run: () => deleteSel(true) },
  { id: "undo", label: "Undo", icon: I.Undo2, keys: "Ctrl+Z", when: () => ui.history.canUndo, run: undo },
  { id: "redo", label: "Redo", icon: I.Redo2, keys: "Ctrl+Y", when: () => ui.history.canRedo, run: redo },
  { id: "new-folder", label: "New folder", icon: I.FolderPlus, keys: "Ctrl+Shift+N", when: inFolder, run: newFolder },
  { id: "new-file", label: "New file", icon: I.FilePlus, when: inFolder, run: newFile },
  { id: "select-all", label: "Select all", icon: I.ListChecks, keys: "Ctrl+A", run: () => pane().selectAll() },
  { id: "invert", label: "Invert selection", icon: I.ListX, keys: "Ctrl+I", run: () => { const p = pane(); p.selected = new Set(p.visible.filter((i) => !p.selected.has(i.path)).map((i) => i.path)); } },
  { id: "copy-path", label: "Copy path", icon: I.Link, keys: "Ctrl+Shift+C", run: copyPaths },
  { id: "info", label: "Properties", icon: I.Info, keys: "Alt+Enter", when: hasSel, run: showInfo },
  { id: "menu", label: "Show menu for selection", icon: I.Ellipsis, keys: "Shift+F10", run: menuAtFocus },
  { id: "terminal", label: "Open terminal here", icon: I.SquareTerminal, when: inFolder, run: () => api.openTerminal(here()!) },
  { id: "vscode", label: "Open in VS Code", icon: I.Code, when: inFolder, run: () => api.openVscode(sel()[0]?.path ?? here()!) },
  { id: "pin", label: "Pin to sidebar", icon: I.Pin, when: () => inFolder() || sel().some((i) => i.isDir), run: () => bookmarkHere(sel().find((i) => i.isDir)?.path ?? pane().folder) },

  { id: "convert", label: "Convert…", icon: I.Wand, when: () => sel().some((i) => !i.isDir), run: showConvert },
  { id: "compress", label: "Compress to ZIP…", icon: I.FileArchive, when: hasSel, run: () => compressSel("zip") },
  { id: "compress-7z", label: "Compress to 7z…", icon: I.FileArchive, when: hasSel, run: () => compressSel("7z") },
  { id: "extract", label: "Extract here", icon: I.PackageOpen, when: () => sel().some((i) => isArchive(i.name)), run: extractSel },

  { id: "new-tab", label: "New tab", icon: I.Plus, keys: "Ctrl+T", run: () => newTab(pane().location) },
  { id: "close-tab", label: "Close tab", icon: I.X, keys: "Ctrl+W", run: () => closeTab() },
  { id: "next-tab", label: "Next tab", keys: "Ctrl+Tab", run: () => (tabs.active = (tabs.active + 1) % tabs.list.length) },
  { id: "prev-tab", label: "Previous tab", keys: "Ctrl+Shift+Tab", run: () => (tabs.active = (tabs.active - 1 + tabs.list.length) % tabs.list.length) },
  { id: "split", label: "Toggle split view", icon: I.Columns2, keys: "Ctrl+\\", run: () => activeTab().toggleSplit() },
  { id: "switch-pane", label: "Switch pane", keys: "F6", when: () => activeTab().panes.length > 1, run: () => { const t = activeTab(); t.active = (t.active + 1) % t.panes.length; } },
  { id: "view-details", label: "Details view", icon: I.List, keys: "Ctrl+1", run: () => viewTransition("fade", () => { pane().view = "details"; }) },
  { id: "view-grid", label: "Grid view", icon: I.LayoutGrid, keys: "Ctrl+2", run: () => viewTransition("fade", () => { pane().view = "grid"; }) },
  { id: "hidden", label: "Show/hide hidden files", icon: I.EyeOff, keys: "Ctrl+H", run: () => (settings.showHidden = !settings.showHidden) },
  { id: "preview-pane", label: "Toggle preview pane", icon: I.PanelRight, keys: "Alt+P", run: () => (settings.previewPane = !settings.previewPane) },

  { id: "folder-sizes", label: "Calculate folder sizes", icon: I.Ruler, keys: "Ctrl+Shift+S", when: inFolder, run: () => pane().calcFolderSizes() },
  { id: "dupes", label: "Find duplicate files here", icon: I.CopyCheck, when: inFolder, run: () => pane().navigate(loc.dupes(here()!)) },
  { id: "usage", label: "Analyze disk space here", icon: I.ChartPie, when: inFolder, run: () => pane().navigate(loc.usage(here()!)) },
  { id: "trash", label: "Open Recycle Bin", icon: I.Trash, run: () => pane().navigate(TRASH) },
  { id: "settings", label: "Settings", icon: I.Settings, keys: "Ctrl+,", run: () => openDialog(SettingsDialog, {}) },
];

export const byId = Object.fromEntries(actions.map((a) => [a.id, a])) as Record<string, Action>;

function item(id: string, label?: string): MenuItem {
  const a = byId[id];
  return { label: label ?? a.label, icon: a.icon, keys: a.keys, run: () => void a.run() };
}


/** Open the context menu at the focused item (keyboard: Shift+F10 / Menu key). */
function menuAtFocus() {
  const p = pane();
  const el = document.querySelector<HTMLElement>(".item.focused") ?? document.querySelector<HTMLElement>(".item.selected");
  const r = el?.getBoundingClientRect();
  const at = r ? { clientX: r.left + 40, clientY: r.bottom - 4 } : { clientX: innerWidth / 2, clientY: innerHeight / 3 };
  openMenu(at, hasSel() ? itemMenu(p) : backgroundMenu(p));
}

/** Formats a selection can be converted to in one click. */
export function convertTargets(paths: string[]): { id: string; label: string }[] {
  const kinds = new Set(paths.map(kindOf));
  const t: { id: string; label: string }[] = [];
  if (kinds.has("image")) t.push({ id: "png", label: "PNG" }, { id: "jpeg", label: "JPG" }, { id: "webp", label: "WEBP" }, { id: "avif", label: "AVIF" }, { id: "ico", label: "ICO" }, { id: "pdf", label: "PDF" });
  if (kinds.has("video")) t.push({ id: "mp4", label: "MP4" }, { id: "gif", label: "GIF" });
  if (kinds.has("video") || kinds.has("audio")) t.push({ id: "mp3", label: "MP3" });
  if (paths.length) t.push({ id: "zip", label: "ZIP" });
  return t;
}

/** A name in `dir` that does not exist yet: "x.zip", "x (2).zip"... */
async function freePath(dir: string, stem: string, ext: string) {
  for (let n = 1; ; n++) {
    const p = join(dir, `${stem}${n > 1 ? ` (${n})` : ""}.${ext}`);
    if (!(await api.pathExists(p))) return p;
  }
}

/** One-click conversion (menu "Convert to" or dropping on the convert dock). */
export async function quickConvert(paths: string[], target: string) {
  const dir = parent(paths[0]) ?? "";
  const stem = baseName(paths[0]).replace(/\.[^.]+$/, "");
  const images = paths.filter((p) => kindOf(p) === "image");
  const media = paths.filter((p) => ["video", "audio"].includes(kindOf(p)));
  const label = (n: number) => t(n === 1 ? "{n} file → {f}" : "{n} files → {f}", { n, f: target.toUpperCase() });
  switch (target) {
    case "png":
    case "jpeg":
    case "webp":
    case "avif":
    case "ico":
      return runTask(label(images.length), () => api.convertImages(images, { format: target, quality: 85 }));
    case "pdf": {
      const out = await freePath(dir, images.length === 1 ? stem : baseName(dir) || "Images", "pdf");
      return runTask(label(images.length), () => api.imagesToPdf(images, out));
    }
    case "mp4":
    case "gif":
    case "mp3": {
      const ff = await api.ffmpegStatus();
      if (!ff.installed) return openDialog(ConvertDialog, { items: await statAll(media) }); // asks before downloading FFmpeg
      return runTask(label(media.length), () => api.mediaConvert(media, target, {}));
    }
    case "zip": {
      const out = await freePath(dir, paths.length === 1 ? stem : baseName(dir) || "Archive", "zip");
      return runTask(t("Compress {n} item(s)", { n: paths.length }), () => api.compress(paths, out, "zip"));
    }
  }
}

async function statAll(paths: string[]): Promise<Item[]> {
  return Promise.all(paths.map(async (p) => ({ ...(await api.stat(p)), path: p })));
}

/** Our own context menu, instant; nothing here opens Windows' legacy UI. */
export function itemMenu(p: Pane): MenuItem[] {
  const items = p.selectedItems;
  const one = items.length === 1 ? items[0] : null;
  const anyFile = items.some((i) => !i.isDir);
  const anyArchive = items.some((i) => isArchive(i.name));
  const m: MenuItem[] = [item("open")];
  if (items.some((i) => i.isDir)) m.push(item("open-tab"));
  if (one && !one.isDir) {
    // Filled in as soon as Windows answers (a few ms); the menu opens immediately.
    const openWith: MenuItem = { label: "Open with", icon: I.AppWindow, submenu: [{ label: "Loading…", disabled: true }] };
    m.push(openWith);
    void api.openWithApps(one.path).then((apps) => {
      const sub: MenuItem[] = apps.length
        ? apps.map((a) => ({ label: a.name, img: a.icon ? thumbUrl(a.icon, 32, "icon") : undefined, run: () => void api.openWithApp(one.path, a.id).catch(errorToast) }))
        : [{ label: "No apps found", disabled: true }];
      // Update through the reactive menu state so an already-open submenu refreshes.
      const live = ui.menu?.items.find((x) => x.label === "Open with");
      if (live) live.submenu = sub;
    });
  }
  if (!p.folder && one) m.push({ label: "Open file location", icon: I.FolderOpen, run: () => { const d = parent(one.path); if (d) p.navigate(d, "push", one.path); } });
  m.push({ separator: true }, item("cut"), item("copy"), item("copy-path"), { separator: true }, item("rename"), item("delete"));
  m.push({ separator: true });
  const targets = convertTargets(items.filter((i) => !i.isDir).map((i) => i.path)).filter((t) => t.id !== "zip");
  if (anyFile && targets.length)
    m.push({
      label: "Convert to",
      icon: I.Wand,
      submenu: [...targets.map((t) => ({ label: t.label, run: () => void quickConvert(items.filter((i) => !i.isDir).map((i) => i.path), t.id) })), { separator: true }, { label: "More options…", run: showConvert }],
    });
  m.push({
    label: "Compress",
    icon: I.FileArchive,
    submenu: [
      { label: "ZIP (.zip)", run: () => compressSel("zip") },
      { label: "7-Zip (.7z)", run: () => compressSel("7z") },
      { label: "Zstandard (.tar.zst)", run: () => compressSel("tar.zst") },
    ],
  });
  if (anyArchive) m.push(item("extract"));
  if (one?.isDir) m.push(item("pin"));
  m.push({ separator: true }, item("info"));
  return m;
}

/** Menu for a place (drive, sidebar folder, home tile, recent, breadcrumb). */
export function placeMenu(path: string, opts: { pinned?: boolean } = {}): MenuItem[] {
  const p = pane();
  return [
    { label: "Open", icon: I.FolderOpen, run: () => p.navigate(path) },
    { label: "Open in new tab", icon: I.SquarePlus, run: () => newTab(path) },
    {
      label: "Open on the other side",
      icon: I.Columns2,
      run: () => {
        const t = activeTab();
        if (t.panes.length === 1) t.toggleSplit();
        t.panes[1 - t.active].navigate(path);
      },
    },
    { separator: true },
    { label: "Search in here", icon: I.Search, run: () => { p.navigate(path); setTimeout(() => window.dispatchEvent(new CustomEvent("cp:find")), 60); } },
    { label: "Analyze disk space", icon: I.ChartPie, run: () => p.navigate(loc.usage(path)) },
    { label: "Find duplicates", icon: I.CopyCheck, run: () => p.navigate(loc.dupes(path)) },
    { separator: true },
    { label: "Copy path", icon: I.Link, run: () => { void navigator.clipboard.writeText(path); toast(t("Path copied"), { ttl: 1400 }); } },
    { label: "Open terminal here", icon: I.SquareTerminal, run: () => void api.openTerminal(path).catch(errorToast) },
    opts.pinned
      ? { label: "Unpin from sidebar", icon: I.PinOff, run: async () => { await api.bookmarkRemove(path); bookmarksVersion.n++; } }
      : { label: "Pin to sidebar", icon: I.Pin, run: () => bookmarkHere(path) },
    { separator: true },
    { label: "Properties", icon: I.Info, run: async () => { const e = await api.stat(path).catch(() => null); if (e) openDialog(InfoDialog, { items: [{ ...e, path }] }); } },
  ];
}

export function backgroundMenu(p: Pane): MenuItem[] {
  const m: MenuItem[] = [
    {
      label: "View",
      icon: I.LayoutGrid,
      submenu: [item("view-details"), item("view-grid"), item("split"), item("preview-pane"), { separator: true }, { label: t(settings.showHidden ? "Hide hidden files" : "Show hidden files"), run: () => (settings.showHidden = !settings.showHidden) }],
    },
    {
      label: "Sort by",
      icon: I.ArrowUpDown,
      submenu: (["name", "modified", "size", "kind"] as const).map((k) => ({ label: t(k[0].toUpperCase() + k.slice(1)) + (p.sortKey === k ? (p.sortDir === 1 ? "  ↑" : "  ↓") : ""), run: () => p.setSort(k) })),
    },
    item("refresh"),
    { separator: true },
  ];
  if (p.folder) {
    m.push(item("paste"), item("undo"), { separator: true }, item("new-folder"), item("new-file"), { separator: true }, item("folder-sizes"), item("terminal"), item("vscode"), item("pin"), { separator: true }, item("dupes"), item("usage"));
  }
  return m;
}
