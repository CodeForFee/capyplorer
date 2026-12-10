<!-- Places: home, known folders, pinned, drives, tools. Everything is a drop target. -->
<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { ChartPie, CopyCheck, House, Settings, Trash } from "@lucide/svelte";
  import { bookmarksVersion, byId, placeMenu } from "../lib/actions.svelte";
  import { size } from "../lib/format";
  import { api } from "../lib/ipc/api";
  import type { Bookmark } from "../lib/ipc/types";
  import { HOME, TRASH, isUnder } from "../lib/paths";
  import { settings } from "../lib/state/settings.svelte";
  import { activePane, newTab } from "../lib/state/tabs.svelte";
  import { openMenu, ui } from "../lib/state/ui.svelte";
  import FileIcon from "./FileIcon.svelte";

  const pane = $derived(activePane());
  let pins = $state<Bookmark[]>([]);
  $effect(() => {
    void bookmarksVersion.n;
    api.bookmarks().then((b) => (pins = b));
  });

  const labels: Record<string, string> = { desktop: "Desktop", downloads: "Downloads", documents: "Documents", pictures: "Pictures", music: "Music", videos: "Videos" };

  // A single highlight that glides between items instead of jumping.
  let scrollEl: HTMLDivElement | undefined = $state();
  let glide = $state({ y: 0, h: 0 });
  $effect(() => {
    void pane.location;
    void ui.drives.length;
    void pins.length;
    requestAnimationFrame(() => {
      const on = scrollEl?.querySelector<HTMLElement>(".item.on");
      glide = on ? { y: on.offsetTop, h: on.offsetHeight } : { y: glide.y, h: 0 };
    });
  });

  const isHere = (p: string) => pane.location.toLowerCase() === p.toLowerCase();
  const go = (p: string, e?: MouseEvent) => (e?.button === 1 ? newTab(p, false) : pane.navigate(p));

  function pinMenu(e: MouseEvent, b: Bookmark) {
    e.preventDefault();
    openMenu(e, placeMenu(b.path, { pinned: true }));
  }
  function menu(e: MouseEvent, path: string) {
    e.preventDefault();
    openMenu(e, placeMenu(path, { pinned: pins.some((p) => p.path.toLowerCase() === path.toLowerCase()) }));
  }

  // Reorder pins by dragging.
  let dragPin = -1;
  function pinDown(e: PointerEvent, i: number) {
    if (e.button !== 0) return;
    dragPin = i;
  }
  function pinOver(i: number) {
    if (dragPin < 0 || dragPin === i) return;
    const l = pins.slice();
    const [x] = l.splice(dragPin, 1);
    l.splice(i, 0, x);
    pins = l;
    dragPin = i;
  }
  function pinUp() {
    if (dragPin >= 0) void api.bookmarkReorder(pins.map((p) => p.path));
    dragPin = -1;
  }

  // Resizable width.
  function resize(e: PointerEvent) {
    const start = e.clientX;
    const w0 = settings.sidebarWidth;
    const mv = (ev: PointerEvent) => (settings.sidebarWidth = Math.max(170, Math.min(420, w0 + ev.clientX - start)));
    const up = () => {
      window.removeEventListener("pointermove", mv);
      window.removeEventListener("pointerup", up);
    };
    window.addEventListener("pointermove", mv);
    window.addEventListener("pointerup", up);
  }
</script>

<nav class="sidebar" style:width="{settings.sidebarWidth}px" onpointerup={pinUp}>
  <div class="scroll" bind:this={scrollEl}>
    <i class="glide" class:show={glide.h > 0} style:transform="translateY({glide.y}px)" style:height="{glide.h}px"></i>
    <button class="item" class:on={pane.location === HOME} onclick={() => go(HOME)}><House size={16} /> {t("Home")}</button>

    <div class="group">{t("Quick access")}</div>
    {#each ui.known.filter((k) => k.id !== "home") as k (k.id)}
      <button class="item" class:on={isHere(k.path)} class:drop={ui.dropTarget === k.path} data-drop={k.path} onclick={(e) => go(k.path, e)} onauxclick={(e) => go(k.path, e)} oncontextmenu={(e) => menu(e, k.path)}>
        <FileIcon item={{ path: k.path, kind: "folder", isDir: true, offline: false }} size={16} />{t(labels[k.id])}
      </button>
    {/each}

    {#if pins.length}
      <div class="group">{t("Pinned")}</div>
      {#each pins as b, i (b.path)}
        <button
          class="item"
          class:on={isHere(b.path)}
          class:drop={ui.dropTarget === b.path}
          data-drop={b.path}
          onclick={(e) => go(b.path, e)}
          onauxclick={(e) => go(b.path, e)}
          oncontextmenu={(e) => pinMenu(e, b)}
          onpointerdown={(e) => pinDown(e, i)}
          onpointerenter={() => pinOver(i)}
          title={b.path}
        >
          <FileIcon item={{ path: b.path, kind: "folder", isDir: true, offline: false }} size={16} /><span class="ellipsis">{b.name}</span>
        </button>
      {/each}
    {/if}

    <div class="group">{t("Drives")}</div>
    {#each ui.drives as d (d.path)}
      <button class="item" class:on={pane.folder ? isUnder(pane.folder + "\\", d.path) || isHere(d.path) : false} class:drop={ui.dropTarget === d.path} data-drop={d.path} onclick={(e) => go(d.path, e)} oncontextmenu={(e) => menu(e, d.path)} title="{size(d.free)} free of {size(d.total)}">
        <FileIcon item={{ path: d.path, kind: "folder", isDir: true, offline: false }} size={16} />
        <span class="ellipsis grow">{d.label || "Local Disk"} <span class="faint">({d.path.slice(0, 2)})</span></span>
        {#if d.total}<span class="free">{size(d.free)}</span>{/if}
      </button>
    {/each}


    <div class="group">{t("Tools")}</div>
    <button class="item" disabled={!pane.folder} onclick={() => byId.usage.run()}><ChartPie size={16} /> {t("Disk space")}</button>
    <button class="item" disabled={!pane.folder} onclick={() => byId.dupes.run()}><CopyCheck size={16} /> {t("Duplicates")}</button>
    <button class="item" class:on={pane.location === TRASH} onclick={() => go(TRASH)}><Trash size={16} /> {t("Recycle Bin")}</button>
  </div>
  <button class="item settings" onclick={() => byId.settings.run()}><Settings size={16} /> {t("Settings")}</button>
  <div class="grip" onpointerdown={resize} role="separator" aria-orientation="vertical"></div>
</nav>

<style>
  .sidebar {
    position: relative;
    display: flex;
    flex-direction: column;
    flex: none;
    padding: 4px 6px 8px 10px;
    min-height: 0;
  }
  .scroll {
    position: relative;
    flex: 1;
    overflow-y: auto;
    overflow-x: hidden;
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding-right: 2px;
  }
  .group {
    margin: 14px 10px 4px;
    font: 600 11px var(--font-ui);
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--text-3);
  }
  .item {
    all: unset;
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 32px;
    padding: 0 10px;
    border-radius: var(--r-s);
    color: var(--text-2);
    transition: background var(--t-fast), color var(--t-fast), transform var(--t-mid) var(--ease-spring);
    flex: none;
  }
  .item:hover {
    background: var(--glass-hover);
    color: var(--text);
  }
  .item:active {
    transform: scale(0.98);
  }
  .item:disabled {
    opacity: 0.4;
  }
  .item.on {
    color: var(--text);
    font-weight: 500;
  }
  .glide {
    position: absolute;
    left: 0;
    right: 2px;
    top: 0;
    border-radius: var(--r-s);
    background: var(--surface);
    box-shadow: 0 1px 2px rgb(0 0 0 / 0.06);
    opacity: 0;
    pointer-events: none;
    transition: transform var(--t-slow) var(--ease-spring), height var(--t-mid) var(--ease-out), opacity var(--t-fast);
  }
  .glide.show {
    opacity: 1;
  }
  .grow {
    flex: 1;
  }
  .free {
    font-size: 11.5px;
    color: var(--text-3);
    font-variant-numeric: tabular-nums;
  }
  .item.drop {
    background: var(--sel-strong);
    box-shadow: inset 0 0 0 2px var(--accent);
  }
  .settings {
    margin-top: 6px;
  }
  .grip {
    position: absolute;
    right: -3px;
    top: 0;
    bottom: 0;
    width: 6px;
    cursor: col-resize;
  }
</style>
