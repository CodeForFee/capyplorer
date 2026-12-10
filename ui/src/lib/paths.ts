import { t } from "./i18n.svelte";
// Locations are plain Windows paths, or virtual views under "cp://".

export const HOME = "cp://home";
export const TRASH = "cp://trash";

export type Location =
  | { kind: "folder"; path: string }
  | { kind: "home" }
  | { kind: "trash" }
  | { kind: "search"; query: string; scope: string | null }
  | { kind: "usage"; root: string }
  | { kind: "dupes"; root: string };

export function parse(loc: string): Location {
  if (!loc.startsWith("cp://")) return { kind: "folder", path: loc };
  const url = new URL(loc.replace("cp://", "http://cp/"));
  const p = url.searchParams;
  switch (url.pathname.slice(1)) {
    case "trash":
      return { kind: "trash" };
    case "search":
      return { kind: "search", query: p.get("q") ?? "", scope: p.get("scope") };
    case "usage":
      return { kind: "usage", root: p.get("root") ?? "C:\\" };
    case "dupes":
      return { kind: "dupes", root: p.get("root") ?? "C:\\" };
    default:
      return { kind: "home" };
  }
}

export const loc = {
  search: (q: string, scope: string | null) => `cp://search?q=${encodeURIComponent(q)}${scope ? `&scope=${encodeURIComponent(scope)}` : ""}`,
  usage: (root: string) => `cp://usage?root=${encodeURIComponent(root)}`,
  dupes: (root: string) => `cp://dupes?root=${encodeURIComponent(root)}`,
};

export function join(dir: string, name: string): string {
  return dir.endsWith("\\") ? dir + name : `${dir}\\${name}`;
}

export function parent(path: string): string | null {
  const t = path.replace(/\\+$/, "");
  const i = t.lastIndexOf("\\");
  if (i < 0) return null;
  if (i === 2 && t[1] === ":") return t.slice(0, 3); // "C:\x" -> "C:\"
  if (t.length <= 3) return null; // drive root
  if (t.startsWith("\\\\") && t.split("\\").length <= 4) return null; // \\server\share
  return t.slice(0, i) || null;
}

export function baseName(path: string): string {
  const t = path.replace(/\\+$/, "");
  if (/^[A-Za-z]:$/.test(t)) return `${t}\\`;
  return t.slice(t.lastIndexOf("\\") + 1) || path;
}

/** Breadcrumb segments: [{name, path}] from the root down. */
export function segments(path: string): { name: string; path: string }[] {
  const out: { name: string; path: string }[] = [];
  let p: string | null = path;
  while (p) {
    out.unshift({ name: baseName(p).replace(/\\$/, ""), path: p });
    p = parent(p);
  }
  return out;
}

export function title(location: string, knownNames: Record<string, string> = {}): string {
  const l = parse(location);
  switch (l.kind) {
    case "home":
      return t("Home");
    case "trash":
      return t("Recycle Bin");
    case "search":
      return `${t("Search")}: ${l.query}`;
    case "usage":
      return `${t("Disk space")}: ${baseName(l.root)}`;
    case "dupes":
      return `${t("Duplicates")}: ${baseName(l.root)}`;
    case "folder":
      return knownNames[l.path.toLowerCase()] ?? baseName(l.path);
  }
}

export function isUnder(path: string, dir: string): boolean {
  const d = dir.replace(/\\+$/, "").toLowerCase() + "\\";
  return path.toLowerCase().startsWith(d);
}
