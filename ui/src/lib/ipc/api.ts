// Typed wrappers for every backend command. One place to see the whole IPC surface.

import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type * as T from "./types";

const call = <R>(cmd: string, args?: Record<string, unknown>) => invoke<R>(cmd, args);

export const api = {
  // file system
  listDir(path: string, pane: number, onBatch: (b: T.Entry[]) => void) {
    const ch = new Channel<T.Entry[]>();
    ch.onmessage = onBatch;
    return call<number>("list_dir", { path, pane, onBatch: ch });
  },
  stat: (path: string) => call<T.Entry>("stat", { path }),
  drives: () => call<T.Drive[]>("drives"),
  knownFolders: () => call<T.KnownFolder[]>("known_folders"),
  watch: (path: string) => call<void>("watch", { path }),
  unwatch: (path: string) => call<void>("unwatch", { path }),
  folderSize: (path: string) => call<{ bytes: number; files: number; dirs: number }>("folder_size", { path }),
  pathExists: (path: string) => call<boolean>("path_exists", { path }),
  completePath: (input: string) => call<string[]>("complete_path", { input }),
  trashList: () => call<T.TrashItem[]>("trash_list"),
  trashRestore: (ids: string[]) => call<void>("trash_restore", { ids }),
  trashPurge: (ids: string[]) => call<void>("trash_purge", { ids }),

  // operations
  submit: (spec: T.JobSpec) => call<number>("job_submit", { spec }),
  pause: (id: number, paused: boolean) => call<void>("job_pause", { id, paused }),
  cancelJob: (id: number) => call<void>("job_cancel", { id }),
  resolve: (id: number, resolution: T.Resolution, applyAll: boolean) => call<void>("job_resolve", { id, resolution, applyAll }),
  undo: () => call<T.HistoryState>("undo"),
  redo: () => call<T.HistoryState>("redo"),
  historyState: () => call<T.HistoryState>("history_state"),
  rename: (path: string, newName: string) => call<string>("rename", { path, newName }),
  renamePreview: (names: string[], rule: T.RenameRule) =>
    call<({ Ok: string } | { Err: string })[]>("rename_preview", { names, rule }),
  batchRename: (dir: string, pairs: [string, string][]) => call<void>("batch_rename", { dir, pairs }),
  createNew: (dir: string, name: string, folder: boolean) => call<string>("create_new", { dir, name, folder }),
  clipboardSet: (paths: string[], cut: boolean) => call<void>("clipboard_set", { paths, cut }),
  clipboardGet: () => call<{ paths: string[]; cut: boolean } | null>("clipboard_get"),
  sameVolume: (a: string, b: string) => call<boolean>("same_volume", { a, b }),

  // search
  search: (query: string, scope: string | null, sort: T.SortKey, offset = 0, limit = 300) =>
    call<T.SearchResult>("search", { query, scope, sort, offset, limit }),
  indexStatus: () => call<T.IndexStatus>("index_status"),
  indexRebuild: () => call<void>("index_rebuild"),
  installIndexer: () => call<boolean>("install_indexer"),

  // shell
  open: (path: string) => call<void>("open_path", { path }),
  openWithApps: (path: string) => call<{ id: string; name: string; icon: string | null }[]>("open_with_apps", { path }),
  openWithApp: (path: string, app: string) => call<void>("open_with_app", { path, app }),
  openTerminal: (dir: string) => call<void>("open_terminal", { dir }),
  openVscode: (path: string) => call<void>("open_vscode", { path }),
  startDrag: (paths: string[]) => call<void>("start_drag", { paths }),
  modifiers: () => call<{ ctrl: boolean; shift: boolean; alt: boolean }>("modifiers"),
  accentColor: () => call<string | null>("accent_color"),
  defaultManagerGet: () => call<boolean>("default_manager_get"),
  defaultManagerSet: (enable: boolean) => call<void>("default_manager_set", { enable }),
  closeWindow: (toTray: boolean) => call<void>("close_window", { toTray }),
  launchPath: () => call<string | null>("launch_path"),
  setBackdrop: (kind: string) => call<void>("set_backdrop", { kind }),
  windowsBuild: () => call<number>("windows_build"),

  // store
  storeGet: (key: string) => call<string | null>("store_get", { key }),
  storeSet: (key: string, value: string) => call<void>("store_set", { key, value }),
  bookmarks: () => call<T.Bookmark[]>("bookmarks"),
  bookmarkAdd: (path: string, name: string) => call<void>("bookmark_add", { path, name }),
  bookmarkRemove: (path: string) => call<void>("bookmark_remove", { path }),
  bookmarkReorder: (paths: string[]) => call<void>("bookmark_reorder", { paths }),
  recent: () => call<string[]>("recent"),

  // previews, converters, tools (long ones return a task id)
  previewText: (path: string) => call<T.TextPreview>("preview_text", { path }),
  imageInfo: (path: string) => call<{ width: number; height: number }>("image_info", { path }),
  archiveList: (path: string) => call<T.ArchiveEntry[]>("archive_list", { path }),
  cancelTask: (id: number) => call<void>("task_cancel", { id }),
  convertImages: (paths: string[], opts: { format: T.ImgFormat; quality: number; maxWidth?: number; maxHeight?: number }) =>
    call<number>("convert_images", { paths, opts }),
  pdfMerge: (paths: string[], out: string) => call<number>("pdf_merge", { paths, out }),
  pdfSplit: (path: string) => call<number>("pdf_split", { path }),
  imagesToPdf: (paths: string[], out: string) => call<number>("images_to_pdf", { paths, out }),
  extract: (path: string) => call<number>("archive_extract", { path }),
  compress: (paths: string[], out: string, format: T.ArchiveFormat) => call<number>("archive_compress", { paths, out, format }),
  ffmpegStatus: () => call<T.FfmpegStatus>("ffmpeg_status"),
  ffmpegInstall: () => call<number>("ffmpeg_install"),
  mediaConvert: (paths: string[], preset: T.MediaPreset, opts: { start?: number; end?: number }) =>
    call<number>("media_convert", { paths, preset, opts }),
  findDuplicates: (roots: string[], minSize: number) => call<number>("find_duplicates", { roots, minSize }),
  diskUsage: (root: string, depth: number) => call<number>("disk_usage", { root, depth }),
  checksums: (path: string) => call<number>("checksums", { path }),
};

export const on = {
  ops: (f: (e: T.OpsEvent) => void): Promise<UnlistenFn> => listen<T.OpsEvent>("ops", (e) => f(e.payload)),
  task: (f: (e: T.TaskEvent) => void) => listen<T.TaskEvent>("task", (e) => f(e.payload)),
  dirChanged: (f: (dir: string) => void) => listen<string>("dir-changed", (e) => f(e.payload)),
  indexStatus: (f: (s: T.IndexStatus) => void) => listen<T.IndexStatus>("index-status", (e) => f(e.payload)),
  openPath: (f: (p: string) => void) => listen<string>("open-path", (e) => f(e.payload)),
  globalSearch: (f: () => void) => listen("global-search", () => f()),
};

/** URL of a shell thumbnail/icon served by the backend. */
export function thumbUrl(path: string, size: number, mode: "thumb" | "icon" = "thumb") {
  return `http://thumb.localhost/?m=${mode}&s=${size}&p=${encodeURIComponent(path)}`;
}

/** URL of raw file bytes (or a WIC-decoded PNG) for Quick Look. */
export function previewUrl(path: string, decode = false) {
  return `http://preview.localhost/?${decode ? "decode=1&" : ""}p=${encodeURIComponent(path)}`;
}
