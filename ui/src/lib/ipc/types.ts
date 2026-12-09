// Mirrors of the Rust types that cross IPC (serde camelCase).

export type FileKind =
  | "folder" | "image" | "video" | "audio" | "document" | "pdf" | "code"
  | "text" | "archive" | "executable" | "font" | "other";

export interface Entry {
  name: string;
  isDir: boolean;
  size: number;
  modified: number;
  created: number;
  hidden: boolean;
  system: boolean;
  link: boolean;
  offline: boolean;
  kind: FileKind;
}

/** An entry plus its full path (what every view works with). */
export interface Item extends Entry {
  path: string;
}

export interface Drive {
  path: string;
  label: string;
  fs: string;
  kind: "fixed" | "removable" | "network" | "optical" | "ram" | "unknown";
  total: number;
  free: number;
}

export interface KnownFolder {
  id: "home" | "desktop" | "downloads" | "documents" | "pictures" | "music" | "videos";
  path: string;
}

export type JobKind = "copy" | "move" | "delete" | "deletePermanent";
export type ConflictPolicy = "ask" | "skip" | "replace" | "keepBoth" | "replaceOlder";
export type Resolution = "skip" | "replace" | "keepBoth" | "cancel";
export type JobState = "queued" | "running" | "paused" | "conflict" | "done" | "failed" | "cancelled";

export interface JobSpec {
  kind: JobKind;
  sources: string[];
  dest?: string;
  policy?: ConflictPolicy;
  verify?: boolean;
}

export interface JobProgress {
  id: number;
  kind: JobKind;
  state: JobState;
  bytesDone: number;
  bytesTotal: number;
  filesDone: number;
  filesTotal: number;
  current: string;
  speed: number;
  dest: string | null;
  errors: string[];
}

export interface Conflict {
  jobId: number;
  src: string;
  dst: string;
  srcSize: number;
  dstSize: number;
  srcModified: number;
  dstModified: number;
}

export interface HistoryState {
  canUndo: boolean;
  canRedo: boolean;
  undoLabel: string | null;
  redoLabel: string | null;
}

export type OpsEvent =
  | { type: "progress"; data: JobProgress }
  | { type: "conflict"; data: Conflict }
  | { type: "history"; data: HistoryState };

export interface Hit extends Entry {
  path: string;
}
export interface SearchResult {
  hits: Hit[];
  total: number;
  elapsedMs: number;
  error: string | null;
}
export type SortKey = "relevance" | "name" | "path" | "size" | "modified";

export interface IndexStatus {
  state: "idle" | "loading" | "building" | "ready";
  files: number;
  volumes: string[];
  source: string;
  building: string | null;
  serviceAvailable: boolean;
}

export interface TextPreview {
  text: string;
  truncated: boolean;
  binary: boolean;
  lang: string;
}

export interface ArchiveEntry {
  name: string;
  size: number;
  isDir: boolean;
}

export interface Progress {
  done: number;
  total: number;
  message: string;
}

export interface TaskEvent {
  id: number;
  kind: string;
  state: "running" | "done" | "failed" | "cancelled";
  progress?: Progress;
  result?: unknown;
  error?: string;
}

export interface BatchResult {
  outputs: string[];
  errors: string[];
}

export interface Bookmark {
  path: string;
  name: string;
}

export interface TrashItem {
  id: string;
  name: string;
  original: string;
  deleted: number;
}

export interface DupGroup {
  size: number;
  paths: string[];
}

export interface UsageNode {
  name: string;
  path: string;
  size: number;
  files: number;
  isDir: boolean;
  children: UsageNode[];
}

export interface RenameRule {
  find: string;
  replace: string;
  regex: boolean;
  caseSensitive: boolean;
  template: string;
  case: "keep" | "lower" | "upper" | "title";
  start: number;
  step: number;
  includeExt: boolean;
}

export type ImgFormat = "png" | "jpeg" | "webp" | "avif" | "ico" | "bmp" | "tiff" | "gif";
export type MediaPreset = "mp4" | "webm" | "compressVideo" | "gif" | "mp3" | "m4a" | "wav" | "flac";
export type ArchiveFormat = "zip" | "7z" | "tar.zst";

export interface FfmpegStatus {
  installed: boolean;
  path: string | null;
  url: string;
  source: string;
  sizeMb: number;
}
