import { locale, t } from "./i18n.svelte";
const units = ["B", "KB", "MB", "GB", "TB"];

export function size(n: number): string {
  if (n < 1024) return `${n} B`;
  let i = 0;
  let v = n;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v < 10 ? v.toFixed(1) : Math.round(v)} ${units[i]}`;
}

// Formatters follow the app language; rebuilt when it changes.
let fmtLocale = "";
let dateFmt: Intl.DateTimeFormat;
let timeFmt: Intl.DateTimeFormat;
let rel: Intl.RelativeTimeFormat;
function fmts() {
  const l = locale();
  if (l !== fmtLocale) {
    fmtLocale = l;
    dateFmt = new Intl.DateTimeFormat(l, { year: "numeric", month: "short", day: "numeric" });
    timeFmt = new Intl.DateTimeFormat(l, { hour: "2-digit", minute: "2-digit" });
    rel = new Intl.RelativeTimeFormat(l, { numeric: "auto" });
  }
}

/** "Today 14:02", "Yesterday 09:10", "3 Mar 2024". */
export function date(ms: number): string {
  if (!ms) return "";
  fmts();
  const d = new Date(ms);
  const now = new Date();
  const days = Math.floor((startOfDay(now) - startOfDay(d)) / 86_400_000);
  if (days === 0) return `${cap(rel.format(0, "day"))} ${timeFmt.format(d)}`;
  if (days === 1) return `${cap(rel.format(-1, "day"))} ${timeFmt.format(d)}`;
  if (days > 1 && days < 7) return `${d.toLocaleDateString(fmtLocale, { weekday: "long" })} ${timeFmt.format(d)}`;
  return dateFmt.format(d);
}

export function dateFull(ms: number): string {
  return ms ? new Date(ms).toLocaleString(locale()) : "";
}

function startOfDay(d: Date) {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
}
const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

export function speed(bps: number): string {
  return `${size(bps)}/s`;
}

export function eta(remainingBytes: number, bps: number): string {
  if (bps <= 0 || remainingBytes <= 0) return "";
  const s = Math.round(remainingBytes / bps);
  if (s < 60) return t("{n}s left", { n: s });
  if (s < 3600) return t("{n} min left", { n: Math.round(s / 60) });
  return t("{n} h left", { n: (s / 3600).toFixed(1) });
}

export function plural(n: number, word: string): string {
  return `${n.toLocaleString()} ${word}${n === 1 ? "" : "s"}`;
}

const kindLabels: Record<string, string> = {
  folder: "Folder",
  image: "Image",
  video: "Video",
  audio: "Audio",
  document: "Document",
  pdf: "PDF document",
  code: "Source code",
  text: "Text",
  archive: "Archive",
  executable: "Application",
  font: "Font",
};

export function kindLabel(kind: string, name: string): string {
  const ext = extOf(name);
  return kindLabels[kind] ? t(kindLabels[kind]) : ext ? t("{ext} file", { ext: ext.toUpperCase() }) : t("File");
}

export function extOf(name: string): string {
  const i = name.lastIndexOf(".");
  return i > 0 && i < name.length - 1 ? name.slice(i + 1).toLowerCase() : "";
}

const kindExt: Record<string, string> = {};
for (const [k, exts] of Object.entries({
  image: "png jpg jpeg jfif gif webp bmp tif tiff ico heic heif avif raw cr2 cr3 nef arw dng psd svg",
  video: "mp4 mkv mov avi webm wmv flv m4v mpg mpeg 3gp",
  audio: "mp3 wav flac aac ogg opus m4a wma aiff",
  pdf: "pdf",
}))
  for (const e of exts.split(" ")) kindExt[e] = k;

/** Coarse kind from a file name (same groups as the backend's FileKind). */
export function kindOf(path: string): string {
  return kindExt[extOf(path)] ?? "other";
}
