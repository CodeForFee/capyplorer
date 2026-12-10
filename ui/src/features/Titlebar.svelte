<!-- Tabs live in the title bar (browser-style); the empty area drags the window. -->
<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { Copy, Minus, Plus, Square, X } from "@lucide/svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api } from "../lib/ipc/api";
  import { title } from "../lib/paths";
  import { settings } from "../lib/state/settings.svelte";
  import { closeTab, moveTab, newTab, tabs } from "../lib/state/tabs.svelte";
  import FileIcon from "./FileIcon.svelte";
  import { flip } from "svelte/animate";
  import { pop } from "../lib/motion/motion";

  const win = getCurrentWindow();
  let maximized = $state(false);
  $effect(() => {
    const sync = () => win.isMaximized().then((m) => (maximized = m));
    void sync();
    const un = win.onResized(sync);
    return () => void un.then((f) => f());
  });

  // Drag to reorder tabs.
  let dragFrom = -1;
  function tabDown(e: PointerEvent, i: number) {
    if (e.button === 1) {
      e.preventDefault();
      closeTab(i);
      return;
    }
    if (e.button !== 0) return;
    tabs.active = i;
    dragFrom = i;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }
  function tabMove(e: PointerEvent) {
    if (dragFrom < 0) return;
    const els = [...document.querySelectorAll<HTMLElement>(".tab")];
    const over = els.findIndex((el) => {
      const r = el.getBoundingClientRect();
      return e.clientX >= r.left && e.clientX < r.right;
    });
    if (over >= 0 && over !== dragFrom) {
      moveTab(dragFrom, over);
      dragFrom = over;
    }
  }
</script>

<header class="titlebar" data-tauri-drag-region>
  <div class="brand" data-tauri-drag-region>
    <img src="/icon.svg" alt="" width="18" height="18" />
  </div>
  <div class="tabs" data-tauri-drag-region>
    {#each tabs.list as tab, i (tab.id)}
      {@const p = tab.pane}
      <div
        class="tab"
        class:active={i === tabs.active}
        animate:flip={{ duration: 220 }}
        in:pop={{ origin: "left center" }}
        onpointerdown={(e) => tabDown(e, i)}
        onpointermove={tabMove}
        onpointerup={() => (dragFrom = -1)}
        data-drop={p.folder ?? undefined}
        role="tab"
        tabindex="0"
        aria-selected={i === tabs.active}
        title={p.location}
      >
        {#if p.folder}<FileIcon item={{ path: p.folder, kind: "folder", isDir: true, offline: false }} size={16} />{/if}
        <span class="ellipsis">{title(p.location)}{tab.panes.length > 1 ? ` | ${title(tab.panes[1 - tab.active].location)}` : ""}</span>
        <button class="x" aria-label={t("Close tab")} onpointerdown={(e) => e.stopPropagation()} onclick={() => closeTab(i)}><X size={12} /></button>
      </div>
    {/each}
    <button class="newtab" aria-label={t("New tab")} onclick={() => newTab()}><Plus size={15} /></button>
  </div>
  <div class="controls">
    <button aria-label={t("Minimize")} onclick={() => win.minimize()}><Minus size={15} strokeWidth={1.5} /></button>
    <button aria-label={t("Maximize")} onclick={() => win.toggleMaximize()}>
      {#if maximized}<Copy size={12} strokeWidth={1.5} />{:else}<Square size={12} strokeWidth={1.5} />{/if}
    </button>
    <button class="close" aria-label={t("Close")} onclick={() => api.closeWindow(settings.closeToTray)}><X size={16} strokeWidth={1.5} /></button>
  </div>
</header>

<style>
  .titlebar {
    height: var(--titlebar-h);
    display: flex;
    align-items: center;
    flex: none;
    padding-left: 10px;
  }
  .brand {
    height: 100%;
    display: grid;
    place-items: center;
    padding: 0 8px 0 4px;
  }
  .tabs {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 2px;
    min-width: 0;
    height: 100%;
    overflow: hidden;
  }
  .tab {
    position: relative;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 30px;
    min-width: 60px;
    max-width: 220px;
    flex: 0 1 220px;
    padding: 0 6px 0 12px;
    border-radius: 10px;
    color: var(--text-2);
    transition: background var(--t-fast), color var(--t-fast);
  }
  .tab:hover {
    background: var(--glass-hover);
  }
  .tab.active {
    color: var(--text);
    background: var(--surface);
    box-shadow: 0 1px 2px rgb(0 0 0 / 0.06);
  }
  .tab span {
    flex: 1;
    min-width: 0;
  }
  .x {
    all: unset;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 6px;
    opacity: 0;
    transition: opacity var(--t-fast), background var(--t-fast);
  }
  .tab:hover .x,
  .tab.active .x {
    opacity: 0.7;
  }
  .x:hover {
    opacity: 1 !important;
    background: var(--glass-press);
  }
  .newtab {
    all: unset;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    margin-left: 4px;
    border-radius: 8px;
    color: var(--text-2);
    transition: background var(--t-fast), transform var(--t-mid) var(--ease-spring);
  }
  .newtab:hover {
    background: var(--glass-hover);
  }
  .newtab:active {
    transform: scale(0.9);
  }
  .controls {
    display: flex;
    height: 100%;
    align-self: flex-start;
  }
  .controls button {
    all: unset;
    width: 46px;
    height: 100%;
    display: grid;
    place-items: center;
    color: var(--text-2);
    transition: background var(--t-fast);
  }
  .controls button:hover {
    background: var(--glass-hover);
    color: var(--text);
  }
  .controls .close:hover {
    background: #c42b1c;
    color: #fff;
  }
</style>
