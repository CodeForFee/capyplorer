// Tabs → panes (1 or 2 side by side) → a location with history, items, selection.

import { api } from "../ipc/api";
import type { Item } from "../ipc/types";
import { HOME, join, parent, parse, title } from "../paths";
import { settings } from "./settings.svelte";
import { errorToast } from "./ui.svelte";

export type SortKey = "name" | "size" | "modified" | "kind" | "created" | "path";
const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

let paneSeq = 1;

export class Pane {
  id = paneSeq++;
  location = $state(HOME);
  private backStack: string[] = [];
  private fwdStack: string[] = [];
  canBack = $state(false);
  /** Direction of the last navigation, for the enter animation. */
  navDir = $state<"forward" | "back" | "none">("none");
  canForward = $state(false);

  items = $state.raw<Item[]>([]);
  /** Folder sizes computed on demand (Explorer never shows these). */
  dirSizes = $state.raw<Record<string, number>>({});
  sizing = $state(false);
  loading = $state(false);
  error = $state<string | null>(null);
  selected = $state.raw<Set<string>>(new Set());
  focus = $state<string | null>(null);
  anchor: string | null = null;
  renaming = $state<string | null>(null);
  sortKey = $state<SortKey>("name");
  sortDir = $state<1 | -1>(1);
  view = $state<"details" | "grid">(settings.view);
  /** Search stats when this pane shows search results. */
  searchInfo = $state<{ total: number; ms: number; error: string | null } | null>(null);
  scrollMemo = new Map<string, number>();
  /** Items per row in the current view (grid keyboard navigation). */
  cols = 1;
  private watched: string | null = null;
  private loadSeq = 0;

  constructor(location = HOME) {
    this.location = location;
  }

  get folder(): string | null {
    const l = parse(this.location);
    return l.kind === "folder" ? l.path : null;
  }

  /** Items in display order (hidden filtered, sorted). */
  visible = $derived.by(() => {
    const showHidden = settings.showHidden;
    const showSystem = settings.showSystem;
    const list = showHidden && showSystem ? this.items.slice() : this.items.filter((i) => (showHidden || !i.hidden) && (showSystem || !(i.system && i.hidden)));
    const k = this.sortKey;
    const d = this.sortDir;
    const ff = settings.foldersFirst;
    const isSearch = parse(this.location).kind === "search";
    if (isSearch && k === "name" && d === 1 && !this.userSorted) return list; // keep relevance order
    list.sort((a, b) => {
      if (ff && a.isDir !== b.isDir) return a.isDir ? -1 : 1;
      let c = 0;
      switch (k) {
        case "size":
          c = (a.isDir ? (this.dirSizes[a.path] ?? -1) : a.size) - (b.isDir ? (this.dirSizes[b.path] ?? -1) : b.size);
          break;
        case "modified":
          c = a.modified - b.modified;
          break;
        case "created":
          c = a.created - b.created;
          break;
        case "kind":
          c = collator.compare(a.kind, b.kind) || collator.compare(ext(a.name), ext(b.name));
          break;
        case "path":
          c = collator.compare(a.path, b.path);
          break;
      }
      return (c || collator.compare(a.name, b.name)) * d;
    });
    return list;
  });
  userSorted = $state(false);

  selectedItems = $derived(this.visible.filter((i) => this.selected.has(i.path)));

  setSort(k: SortKey) {
    if (this.sortKey === k) this.sortDir = this.sortDir === 1 ? -1 : 1;
    else {
      this.sortKey = k;
      this.sortDir = k === "size" || k === "modified" || k === "created" ? -1 : 1;
    }
    this.userSorted = true;
  }

  /** Go somewhere. `mode` decides history and transition direction. */
  navigate(to: string, mode: "push" | "up" | "back" | "forward" | "replace" | "refresh" = "push", select?: string) {
    if (mode === "push" && to === this.location) return this.refresh();
    if (this.folder) this.scrollMemo.set(this.location, this.scrollTop);
    if (mode === "push" || mode === "up") {
      this.backStack.push(this.location);
      this.fwdStack = [];
    }
    this.syncHist();
    const dir = mode === "back" || mode === "up" ? "back" : mode === "replace" || mode === "refresh" ? "none" : "forward";
    // The new content animates in on its own (see Pane.svelte). Nothing waits
    // for the disk here, so navigation never freezes the screen.
    this.navDir = dir;
    this.location = to;
    this.userSorted = false;
    this.selected = new Set(select ? [select] : []);
    this.focus = select ?? null;
    this.anchor = select ?? null;
    void this.load(true);
  }

  back() {
    const to = this.backStack.pop();
    if (to === undefined) return;
    this.fwdStack.push(this.location);
    // Coming back selects the folder we came from, like Explorer.
    const came = this.folder;
    this.navigate(to, "back", came ?? undefined);
  }

  forward() {
    const to = this.fwdStack.pop();
    if (to === undefined) return;
    this.backStack.push(this.location);
    this.navigate(to, "forward");
  }

  up() {
    const f = this.folder;
    if (!f) return;
    const p = parent(f);
    this.navigate(p ?? HOME, "up", f); // spatially "back"
  }

  private syncHist() {
    this.canBack = this.backStack.length > 0;
    this.canForward = this.fwdStack.length > 0;
  }

  scrollTop = $state(0);

  refresh() {
    return this.load(false);
  }

  /**
   * Load the location. Resolves as soon as the first batch is on screen so a
   * view transition can capture it; the rest keeps streaming in.
   */
  load(fresh: boolean): Promise<void> {
    const seq = ++this.loadSeq;
    const l = parse(this.location);
    if (fresh) {
      this.dirSizes = {};
      this.sizing = false;
    }
    this.error = null;
    this.searchInfo = null;
    if (this.watched && this.watched !== this.folder) {
      void api.unwatch(this.watched);
      this.watched = null;
    }
    if (l.kind !== "folder") {
      if (l.kind === "search") return this.runSearch(seq, l.query, l.scope);
      this.items = [];
      return Promise.resolve();
    }
    const dir = l.path;
    if (this.watched !== dir) {
      void api.watch(dir);
      this.watched = dir;
    }
    this.loading = true;
    let acc: Item[] = [];
    let frame = 0;
    let first = true;
    return new Promise<void>((resolveFirst) => {
      const flush = () => {
        frame = 0;
        if (seq !== this.loadSeq) return;
        this.items = acc.slice();
      };
      const timer = setTimeout(resolveFirst, 180); // slow disk: don't hold the transition
      api
        .listDir(dir, this.id, (batch) => {
          if (seq !== this.loadSeq) return;
          for (const e of batch) acc.push({ ...e, path: join(dir, e.name) });
          if (first) {
            first = false;
            flush();
            clearTimeout(timer);
            resolveFirst();
          } else if (!frame) frame = requestAnimationFrame(flush);
        })
        .then(() => {
          if (seq !== this.loadSeq) return;
          if (frame) cancelAnimationFrame(frame);
          flush();
          if (!fresh) this.pruneSelection();
        })
        .catch((e) => {
          if (seq !== this.loadSeq || String(e) === "cancelled") return;
          this.items = [];
          this.error = String(e);
          if (!fresh) errorToast(e);
        })
        .finally(() => {
          clearTimeout(timer);
          resolveFirst();
          if (seq === this.loadSeq) this.loading = false;
        });
    });
  }

  /** Measure every folder shown, a few at a time, filling the Size column as results arrive. */
  async calcFolderSizes() {
    if (this.sizing) return;
    const seq = this.loadSeq;
    const dirs = this.visible.filter((i) => i.isDir && this.dirSizes[i.path] === undefined).map((i) => i.path);
    if (!dirs.length) return;
    this.sizing = true;
    let next = 0;
    const worker = async () => {
      while (next < dirs.length && seq === this.loadSeq) {
        const d = dirs[next++];
        const r = await api.folderSize(d).catch(() => null);
        if (r && seq === this.loadSeq) this.dirSizes = { ...this.dirSizes, [d]: r.bytes };
      }
    };
    await Promise.all([worker(), worker(), worker()]);
    this.sizing = false;
  }

  private async runSearch(seq: number, q: string, scope: string | null) {
    this.loading = true;
    try {
      const r = await api.search(q, scope, "relevance", 0, 2000);
      if (seq !== this.loadSeq) return;
      this.items = r.hits.map((h) => ({ ...h }));
      this.searchInfo = { total: r.total, ms: r.elapsedMs, error: r.error };
    } catch (e) {
      if (seq === this.loadSeq) this.error = String(e);
    } finally {
      if (seq === this.loadSeq) this.loading = false;
    }
  }

  private pruneSelection() {
    if (!this.selected.size) return;
    const have = new Set(this.items.map((i) => i.path));
    const next = new Set([...this.selected].filter((p) => have.has(p)));
    if (next.size !== this.selected.size) this.selected = next;
  }

  // ---- selection ----
  select(path: string, mods: { ctrl?: boolean; shift?: boolean } = {}) {
    const vis = this.visible;
    if (mods.shift && this.anchor) {
      const a = vis.findIndex((i) => i.path === this.anchor);
      const b = vis.findIndex((i) => i.path === path);
      if (a >= 0 && b >= 0) {
        const [lo, hi] = a < b ? [a, b] : [b, a];
        const range = vis.slice(lo, hi + 1).map((i) => i.path);
        this.selected = new Set(mods.ctrl ? [...this.selected, ...range] : range);
        this.focus = path;
        return;
      }
    }
    if (mods.ctrl) {
      const s = new Set(this.selected);
      if (s.has(path)) s.delete(path);
      else s.add(path);
      this.selected = s;
    } else {
      this.selected = new Set([path]);
    }
    this.anchor = path;
    this.focus = path;
  }

  selectAll() {
    this.selected = new Set(this.visible.map((i) => i.path));
  }

  clearSelection() {
    this.selected = new Set();
  }

  /** Move focus by `delta` rows (or to an absolute index with `abs`). */
  moveFocus(delta: number, extend = false, abs?: number) {
    const vis = this.visible;
    if (!vis.length) return;
    const cur = vis.findIndex((i) => i.path === this.focus);
    const next = Math.max(0, Math.min(vis.length - 1, abs ?? (cur < 0 ? 0 : cur + delta)));
    const p = vis[next].path;
    if (extend) this.select(p, { shift: true });
    else this.select(p);
  }

  /** Type-ahead: jump to the next item starting with `prefix`. */
  jumpTo(prefix: string) {
    const vis = this.visible;
    const p = prefix.toLowerCase();
    const start = Math.max(0, vis.findIndex((i) => i.path === this.focus));
    for (let k = 0; k < vis.length; k++) {
      const i = vis[(start + (prefix.length === 1 ? k + 1 : k)) % vis.length];
      if (i.name.toLowerCase().startsWith(p)) {
        this.select(i.path);
        return;
      }
    }
  }

  get title() {
    return title(this.location);
  }
}

export class Tab {
  id = paneSeq++;
  panes = $state<Pane[]>([]);
  active = $state(0);

  constructor(locations: string[] = [HOME], active = 0) {
    this.panes = locations.map((l) => new Pane(l));
    this.active = Math.min(active, this.panes.length - 1);
  }

  get pane(): Pane {
    return this.panes[this.active] ?? this.panes[0];
  }

  toggleSplit() {
    if (this.panes.length === 1) {
      this.panes = [...this.panes, new Pane(this.pane.location)];
      void this.panes[1].load(true);
      this.active = 1;
    } else {
      this.panes = [this.pane];
      this.active = 0;
    }
  }
}

export const tabs = $state({ list: [] as Tab[], active: 0 });

export function activeTab(): Tab {
  return tabs.list[tabs.active] ?? tabs.list[0];
}
export function activePane(): Pane {
  return activeTab().pane;
}

export function newTab(location = HOME, focus = true) {
  const t = new Tab([location]);
  tabs.list = [...tabs.list.slice(0, tabs.active + 1), t, ...tabs.list.slice(tabs.active + 1)];
  if (focus) tabs.active = tabs.list.indexOf(t);
  void t.pane.load(true);
  return t;
}

export function closeTab(i = tabs.active) {
  if (tabs.list.length === 1) {
    tabs.list[0].pane.navigate(HOME);
    return;
  }
  tabs.list = tabs.list.filter((_, k) => k !== i);
  tabs.active = Math.min(tabs.active, tabs.list.length - 1);
}

export function moveTab(from: number, to: number) {
  const l = tabs.list.slice();
  const [t] = l.splice(from, 1);
  l.splice(to, 0, t);
  const activeId = tabs.list[tabs.active].id;
  tabs.list = l;
  tabs.active = l.findIndex((x) => x.id === activeId);
}

// ---- session ----
interface Session {
  tabs: { panes: string[]; active: number }[];
  active: number;
}

export async function restoreSession(launch: string | null) {
  let s: Session | null = null;
  try {
    const raw = await api.storeGet("session");
    if (raw) s = JSON.parse(raw);
  } catch {
    /* ignore */
  }
  if (s?.tabs?.length) {
    tabs.list = s.tabs.map((t) => new Tab(t.panes, t.active));
    tabs.active = Math.min(s.active, tabs.list.length - 1);
  } else {
    tabs.list = [new Tab([HOME])];
    tabs.active = 0;
  }
  if (launch) newTab(launch);
  for (const t of tabs.list) for (const p of t.panes) void p.load(true);

  $effect.root(() => {
    let timer: ReturnType<typeof setTimeout>;
    $effect(() => {
      const snap: Session = { tabs: tabs.list.map((t) => ({ panes: t.panes.map((p) => p.location), active: t.active })), active: tabs.active };
      const json = JSON.stringify(snap);
      clearTimeout(timer);
      timer = setTimeout(() => api.storeSet("session", json), 600);
    });
  });
}

/** Refresh every pane showing `dir` (watcher events). */
export function refreshDir(dir: string) {
  const d = dir.toLowerCase().replace(/\\+$/, "");
  for (const t of tabs.list)
    for (const p of t.panes) {
      const f = p.folder?.toLowerCase().replace(/\\+$/, "");
      if (f === d) void p.refresh();
    }
}

function ext(n: string) {
  const i = n.lastIndexOf(".");
  return i > 0 ? n.slice(i + 1) : "";
}
