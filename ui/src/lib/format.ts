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

const dateFmt = new Intl.DateTimeFormat(undefined, { year: "numeric", month: "short", day: "numeric" });
const timeFmt = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit" });
const rel = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });

/** "Today 14:02", "Yesterday 09:10", "3 Mar 2024". */
export function date(ms: number): string {
  if (!ms) return "";
  const d = new Date(ms);
  const now = new Date();
  const days = Math.floor((startOfDay(now) - startOfDay(d)) / 86_400_000);
  if (days === 0) return `${cap(rel.format(0, "day"))} ${timeFmt.format(d)}`;
  if (days === 1) return `${cap(rel.format(-1, "day"))} ${timeFmt.format(d)}`;
  if (days > 1 && days < 7) return `${d.toLocaleDateString(undefined, { weekday: "long" })} ${timeFmt.format(d)}`;
  return dateFmt.format(d);
}

export function dateFull(ms: number): string {
  return ms ? new Date(ms).toLocaleString() : "";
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
  if (s < 60) return `${s}s left`;
  if (s < 3600) return `${Math.round(s / 60)} min left`;
  return `${(s / 3600).toFixed(1)} h left`;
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
  return kindLabels[kind] ?? (ext ? `${ext.toUpperCase()} file` : "File");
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
