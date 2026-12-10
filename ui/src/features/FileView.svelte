<!-- Details list or thumbnail grid for a folder or search results. -->
<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { ArrowDown, ArrowUp, CloudOff, Link2 } from "@lucide/svelte";
  import { backgroundMenu, commitRename, convertTargets, itemMenu, openItem } from "../lib/actions.svelte";
  import { date, kindLabel, size } from "../lib/format";
  import { api } from "../lib/ipc/api";
  import type { Item } from "../lib/ipc/types";
  import { parent, parse } from "../lib/paths";
  import { settings } from "../lib/state/settings.svelte";
  import { newTab, type Pane, type SortKey } from "../lib/state/tabs.svelte";
  import { openMenu, ui } from "../lib/state/ui.svelte";
  import Virtual from "../lib/virtual/Virtual.svelte";
  import FileIcon from "./FileIcon.svelte";

  let { pane, active }: { pane: Pane; active: boolean } = $props();

  let list: Virtual<Item> | undefined = $state();
  let el: HTMLDivElement | undefined = $state();
  let cols = $state(1);
  const isSearch = $derived(parse(pane.location).kind !== "folder");
  const grid = $derived(pane.view === "grid");
  const cell = $derived(settings.gridSize);
  const rowH = $derived(grid ? cell + 44 : 30);

  // Keep the focused item on screen when keyboard moves it.
  $effect(() => {
    const f = pane.focus;
    if (!f || !list) return;
    const i = pane.visible.findIndex((x) => x.path === f);
    list.ensureVisible(i);
  });

  // Restore scroll position when coming back to a folder.
  $effect(() => {
    const loc = pane.location;
    if (el) el.scrollTop = pane.scrollMemo.get(loc) ?? 0;
  });

  // Keyboard navigation in grid mode moves by whole rows.
  $effect(() => {
    pane.cols = grid ? cols : 1;
  });

  const columns: { key: SortKey; label: string; cls: string }[] = [
    { key: "name", label: "Name", cls: "c-name" },
    { key: "modified", label: "Modified", cls: "c-date" },
    { key: "kind", label: "Type", cls: "c-kind" },
    { key: "size", label: "Size", cls: "c-size" },
  ];

  // ---- pointer: select, open, drag out, rubber band ----
  let press: { x: number; y: number; item: Item | null; dragged: boolean } | null = null;
  // Press-and-hold on a file opens the radial convert menu; moving first is a drag.
  const HOLD_MS = 340;
  let holdTimer: ReturnType<typeof setTimeout> | undefined;
  let holdDelay: ReturnType<typeof setTimeout> | undefined;
  function cancelHold() {
    clearTimeout(holdTimer);
    clearTimeout(holdDelay);
    ui.hold = null;
  }
  let band = $state<{ x1: number; y1: number; x2: number; y2: number } | null>(null);
  let bandBase: Set<string> = new Set();

  function contentPoint(e: PointerEvent) {
    const r = el!.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top + el!.scrollTop };
  }

  function down(e: PointerEvent, item: Item | null) {
    if (e.button === 1 && item?.isDir) {
      e.preventDefault();
      newTab(item.path, false);
      return;
    }
    if (e.button !== 0) return;
    press = { x: e.clientX, y: e.clientY, item, dragged: false };
    if (item && !e.ctrlKey && !e.shiftKey) {
      const at = { x: e.clientX, y: e.clientY };
      // Show the ring only after a short pause so plain clicks don't flash it.
      holdDelay = setTimeout(() => (ui.hold = at), 120);
      holdTimer = setTimeout(() => {
        ui.hold = null;
        const paths = (pane.selected.has(item.path) ? pane.selectedItems : [item]).map((i) => i.path);
        const files = paths.filter((p) => !pane.visible.find((i) => i.path === p)?.isDir);
        const targets = convertTargets(files.length ? files : paths).filter((t) => files.length || t.id === "zip");
        if (!targets.length) return;
        press = null;
        ui.radial = { ...at, paths: files.length ? files : paths, targets };
      }, HOLD_MS);
    }
    if (item) {
      if (!pane.selected.has(item.path) || e.ctrlKey || e.shiftKey) pane.select(item.path, { ctrl: e.ctrlKey, shift: e.shiftKey });
      else pane.focus = item.path;
    } else if (el && (e.target === el || (e.target as HTMLElement).classList.contains("spacer")) && e.offsetX < el.clientWidth) {
      const p = contentPoint(e);
      band = { x1: p.x, y1: p.y, x2: p.x, y2: p.y };
      bandBase = e.ctrlKey ? new Set(pane.selected) : new Set();
      if (!e.ctrlKey) pane.clearSelection();
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    }
  }

  function move(e: PointerEvent) {
    if (!press) return;
    if (band) {
      const p = contentPoint(e);
      band = { ...band, x2: p.x, y2: p.y };
      const idx = list?.indicesIn(band.x1, band.y1, band.x2, band.y2) ?? [];
      const vis = pane.visible;
      pane.selected = new Set([...bandBase, ...idx.map((i) => vis[i].path)]);
      autoScroll(e);
      return;
    }
    if (press.item && !press.dragged && Math.hypot(e.clientX - press.x, e.clientY - press.y) > 6) {
      cancelHold();
      press.dragged = true;
      const paths = pane.selectedItems.map((i) => i.path);
      if (paths.length) void api.startDrag(paths);
      press = null;
    }
  }

  function up(e: PointerEvent) {
    cancelHold();
    // Plain click on an already-selected item collapses the selection to it.
    if (press?.item && !press.dragged && !e.ctrlKey && !e.shiftKey && pane.selected.size > 1) pane.select(press.item.path);
    press = null;
    band = null;
  }

  function autoScroll(e: PointerEvent) {
    const r = el!.getBoundingClientRect();
    if (e.clientY < r.top + 24) el!.scrollTop -= 18;
    else if (e.clientY > r.bottom - 24) el!.scrollTop += 18;
  }

  function context(e: MouseEvent, item: Item | null) {
    e.preventDefault();
    if (item && !pane.selected.has(item.path)) pane.select(item.path);
    if (!item) pane.clearSelection();
    openMenu(e, item ? itemMenu(pane) : backgroundMenu(pane));
  }

  function renameKey(e: KeyboardEvent, item: Item) {
    const input = e.currentTarget as HTMLInputElement;
    if (e.key === "Enter") commitRename(item, input.value.trim());
    else if (e.key === "Escape") pane.renaming = null;
    e.stopPropagation();
  }

  function focusRename(node: HTMLInputElement, item: Item) {
    node.focus();
    const dot = item.isDir ? -1 : item.name.lastIndexOf(".");
    node.setSelectionRange(0, dot > 0 ? dot : item.name.length);
  }

</script>

<div class="view" class:grid class:active>
  {#if !grid}
    <div class="header" class:search={isSearch}>
      {#each columns as c (c.key)}
        <button class="col {c.cls}" class:sorted={pane.sortKey === c.key} onclick={() => pane.setSort(c.key)}>
          {t(c.label)}
          {#if pane.sortKey === c.key && (pane.userSorted || !isSearch)}
            {#if pane.sortDir === 1}<ArrowUp size={12} />{:else}<ArrowDown size={12} />{/if}
          {/if}
        </button>
        {#if c.key === "name" && isSearch}
          <button class="col c-path" class:sorted={pane.sortKey === "path"} onclick={() => pane.setSort("path")}>{t("Folder")}</button>
        {/if}
      {/each}
      {#if pane.folder && pane.visible.some((i) => i.isDir)}
        <button class="calc" disabled={pane.sizing} title={t("Measure the size of every folder here")} onclick={() => pane.calcFolderSizes()}>
          {pane.sizing ? t("Measuring…") : t("Folder sizes")}
        </button>
      {/if}
    </div>
  {/if}

  <Virtual
    bind:this={list}
    bind:el
    bind:cols
    bind:scrollTop={pane.scrollTop}
    items={pane.visible}
    rowHeight={rowH}
    cellWidth={grid ? cell : 0}
    gap={grid ? 6 : 0}
    padding={grid ? 10 : 4}
    data-drop={pane.folder ?? undefined}
    onpointerdown={(e: PointerEvent) => down(e, null)}
    onpointermove={move}
    onpointerup={up}
    oncontextmenu={(e: MouseEvent) => context(e, null)}
    role="listbox"
    aria-multiselectable="true"
    tabindex="-1"
    style="view-transition-name: {active ? 'pane-content' : 'none'}"
  >
    {#snippet row(item: Item, i: number, pos: { x: number; y: number; w: number })}
      {@const selected = pane.selected.has(item.path)}
      <div
        class="item"
        class:selected
        class:focused={pane.focus === item.path && active}
        class:cut={ui.cut.has(item.path)}
        class:hidden={item.hidden}
        class:drop={ui.dropTarget === item.path}
        style:transform="translate({pos.x}px, {pos.y}px)"
        style:width="{grid ? pos.w : pos.w - 8}px"
        style:height="{rowH - (grid ? 6 : 2)}px"
        style:--i={Math.min(i, 24)}
        data-drop={item.isDir ? item.path : undefined}
        role="option"
        aria-selected={selected}
        tabindex="-1"
        onpointerdown={(e) => { e.stopPropagation(); down(e, item); }}
        ondblclick={() => openItem(item)}
        oncontextmenu={(e) => { e.stopPropagation(); context(e, item); }}
      >
        {#if grid}
          <div class="thumb" style:height="{cell - 8}px"><FileIcon {item} size={cell - 16} thumb /></div>
          {#if pane.renaming === item.path}
            <input class="rename field" value={item.name} use:focusRename={item} onkeydown={(e) => renameKey(e, item)} onblur={(e) => commitRename(item, e.currentTarget.value.trim())} onpointerdown={(e) => e.stopPropagation()} />
          {:else}
            <div class="gname" title={item.name}>
              {item.name}
            </div>
          {/if}
        {:else}
          <div class="c-name cell">
            <FileIcon {item} size={18} />
            {#if pane.renaming === item.path}
              <input class="rename field" value={item.name} use:focusRename={item} onkeydown={(e) => renameKey(e, item)} onblur={(e) => commitRename(item, e.currentTarget.value.trim())} onpointerdown={(e) => e.stopPropagation()} />
            {:else}
              <span class="ellipsis name">{item.name}</span>
              {#if item.link}<Link2 size={12} class="faint" />{/if}
              {#if item.offline}<CloudOff size={12} class="faint" />{/if}
            {/if}
          </div>
          {#if isSearch}<div class="c-path cell ellipsis faint" title={item.path}>{parent(item.path)}</div>{/if}
          <div class="c-date cell muted">{date(item.modified)}</div>
          <div class="c-kind cell muted ellipsis">{kindLabel(item.kind, item.name)}</div>
          <div class="c-size cell mono muted">
            {#if !item.isDir}{size(item.size)}{:else if pane.dirSizes[item.path] !== undefined}<span class="dsize">{size(pane.dirSizes[item.path])}</span>{/if}
          </div>
        {/if}
      </div>
    {/snippet}
  </Virtual>

  {#if band}
    <div
      class="band"
      style:left="{Math.min(band.x1, band.x2)}px"
      style:top="{Math.min(band.y1, band.y2) - (el?.scrollTop ?? 0) + (grid ? 0 : 30)}px"
      style:width="{Math.abs(band.x2 - band.x1)}px"
      style:height="{Math.abs(band.y2 - band.y1)}px"
    ></div>
  {/if}
</div>

<style>
  .view {
    position: relative;
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
  .view :global(.vscroll) {
    flex: 1;
    outline: none;
  }
  .header {
    display: flex;
    height: 30px;
    padding: 0 8px 0 4px;
    border-bottom: 1px solid var(--stroke);
    flex: none;
  }
  .col {
    all: unset;
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 0 10px;
    font-size: 12px;
    color: var(--text-3);
    border-radius: var(--r-xs);
    transition: background var(--t-fast), color var(--t-fast);
  }
  .col:hover {
    background: var(--glass-hover);
    color: var(--text-2);
  }
  .col.sorted {
    color: var(--text);
  }
  .calc {
    all: unset;
    align-self: center;
    margin-left: 6px;
    padding: 3px 9px;
    border-radius: 999px;
    font-size: 11.5px;
    color: var(--accent);
    background: var(--sel);
    white-space: nowrap;
    transition: background var(--t-fast);
  }
  .calc:hover {
    background: var(--sel-strong);
  }
  .calc:disabled {
    opacity: 0.7;
  }
  .dsize {
    color: var(--accent);
    animation: fade-in var(--t-mid) var(--ease-out);
  }
  @keyframes fade-in {
    from {
      opacity: 0;
    }
  }
  .c-name {
    flex: 1 1 auto;
    min-width: 180px;
  }
  .c-path {
    flex: 0 1 30%;
    min-width: 0;
  }
  .c-date {
    flex: 0 0 168px;
  }
  .c-kind {
    flex: 0 0 132px;
  }
  .c-size {
    flex: 0 0 88px;
    justify-content: flex-end;
    text-align: right;
  }

  .item {
    position: absolute;
    left: 0;
    top: 0;
    display: flex;
    align-items: center;
    border-radius: var(--r-s);
    margin-left: 4px;
    transition: background var(--t-fast);
    contain: layout style;
  }
  .grid .item {
    margin: 0;
    flex-direction: column;
    justify-content: flex-start;
    padding: 6px 4px 4px;
    gap: 4px;
  }
  .item:hover {
    background: var(--glass-hover);
  }
  .item.selected {
    background: var(--sel);
    box-shadow: inset 0 0 0 1px rgb(var(--accent-rgb) / 0.22);
  }
  .item.focused {
    box-shadow: inset 0 0 0 1px rgb(var(--accent-rgb) / 0.55);
  }
  .item.drop {
    background: var(--sel-strong);
    box-shadow: inset 0 0 0 2px var(--accent);
    transform: scale(1.01);
  }
  .item.cut,
  .item.hidden {
    opacity: 0.5;
  }
  .cell {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 10px;
    min-width: 0;
    height: 100%;
  }
  .name {
    min-width: 0;
  }
  .thumb {
    width: 100%;
    display: grid;
    place-items: center;
  }
  .gname {
    width: 100%;
    text-align: center;
    font-size: 12px;
    line-height: 16px;
    max-height: 32px;
    overflow: hidden;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    word-break: break-word;
  }
  .rename {
    height: 24px;
    flex: 1;
    min-width: 0;
    padding: 0 6px;
  }
  .grid .rename {
    width: 100%;
    flex: none;
    text-align: center;
  }
  .band {
    position: absolute;
    pointer-events: none;
    border-radius: 4px;
    background: rgb(var(--accent-rgb) / 0.12);
    border: 1px solid rgb(var(--accent-rgb) / 0.6);
  }
</style>
