<script lang="ts">
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { actions, dropFiles, openSelection } from "./lib/actions.svelte";
  import { api, on } from "./lib/ipc/api";
  import { activePane, activeTab, newTab, refreshDir, tabs } from "./lib/state/tabs.svelte";
  import { ui } from "./lib/state/ui.svelte";
  import RadialConvert from "./features/RadialConvert.svelte";
  import DialogHost from "./features/DialogHost.svelte";
  import Menu from "./features/Menu.svelte";
  import OpsPanel from "./features/OpsPanel.svelte";
  import Palette from "./features/Palette.svelte";
  import Pane from "./features/Pane.svelte";
  import QuickLook from "./features/QuickLook.svelte";
  import Sidebar from "./features/Sidebar.svelte";
  import Titlebar from "./features/Titlebar.svelte";
  import Toasts from "./features/Toasts.svelte";
  import Toolbar from "./features/Toolbar.svelte";

  const tab = $derived(activeTab());

  // ---- backend events ----
  $effect(() => {
    const subs = [
      on.dirChanged(refreshDir),
      on.indexStatus((s) => (ui.index = s)),
      on.openPath((p) => newTab(p)),
      on.globalSearch(() => (ui.palette = { mode: "search", query: "" })),
      getCurrentWebview().onDragDropEvent((e) => {
        const p = e.payload;
        if (p.type === "leave") return void (ui.dropTarget = null);
        const dpr = window.devicePixelRatio || 1;
        const el = document.elementFromPoint(p.position.x / dpr, p.position.y / dpr)?.closest<HTMLElement>("[data-drop]");
        const target = el?.dataset.drop ?? null;
        if (p.type === "over" || p.type === "enter") ui.dropTarget = target;
        else if (p.type === "drop") {
          ui.dropTarget = null;
          const dest = target ?? activePane().folder;
          if (dest) void dropFiles(p.paths, dest);
        }
      }),
      getCurrentWindow().onFocusChanged(({ payload }) => {
        if (payload) api.drives().then((d) => { ui.drives = d; });
      }),
    ];
    api.indexStatus().then((s) => (ui.index = s));
    return () => subs.forEach((s) => s.then((f) => f()));
  });

  // ---- keyboard ----
  const keyNames: Record<string, string> = {
    Delete: "Del",
    ArrowLeft: "Left",
    ArrowRight: "Right",
    ArrowUp: "Up",
    ArrowDown: "Down",
    " ": "Space",
  };
  const shortcuts = new Map(actions.filter((a) => a.keys).map((a) => [a.keys!, a]));
  let typeAhead = "";
  let typeTimer: ReturnType<typeof setTimeout>;

  function combo(e: KeyboardEvent) {
    const k = keyNames[e.key] ?? (e.key.length === 1 ? e.key.toUpperCase() : e.key);
    return [e.ctrlKey && "Ctrl", e.shiftKey && "Shift", e.altKey && "Alt", k].filter(Boolean).join("+");
  }

  function keydown(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    if (t.closest("input, textarea, select, [contenteditable]") || ui.dialogs.length || ui.palette || ui.quickLook) return;
    if (ui.menu || ui.radial) return; // these handle their own keys
    const c = combo(e);
    const p = activePane();
    const a = shortcuts.get(c);
    if (a && (a.when?.() ?? true)) {
      e.preventDefault();
      void a.run();
      return;
    }
    const grid = p.view === "grid" && p.cols > 1;
    const step = { Down: grid ? p.cols : 1, Up: grid ? -p.cols : -1, Right: grid ? 1 : 0, Left: grid ? -1 : 0 } as Record<string, number>;
    const base = c.replace(/^Shift\+/, "");
    if (base in step && step[base] !== 0) {
      e.preventDefault();
      p.moveFocus(step[base], e.shiftKey);
    } else if (base === "Home" || base === "End") {
      e.preventDefault();
      p.moveFocus(0, e.shiftKey, base === "Home" ? 0 : p.visible.length - 1);
    } else if (base === "PageDown" || base === "PageUp") {
      e.preventDefault();
      p.moveFocus(base === "PageDown" ? 20 : -20, e.shiftKey);
    } else if (c === "Backspace") {
      e.preventDefault();
      p.up();
    } else if (c === "Escape") {
      p.clearSelection();
      ui.cut = new Set();
    } else if (c === "Alt+Enter") {
      openSelection();
    } else if (e.key.length === 1 && !e.ctrlKey && !e.altKey && e.key !== " ") {
      // Type-ahead: jump to the first matching name.
      typeAhead += e.key;
      clearTimeout(typeTimer);
      typeTimer = setTimeout(() => (typeAhead = ""), 700);
      p.jumpTo(typeAhead);
    }
  }

  // Mouse back/forward buttons.
  function mouseup(e: MouseEvent) {
    if (e.button === 3) activePane().back();
    else if (e.button === 4) activePane().forward();
  }
</script>

<svelte:window onkeydown={keydown} onmouseup={mouseup} oncontextmenu={(e) => e.preventDefault()} />


<div class="app">
  <Titlebar />
  <Toolbar />
  <div class="body">
    <Sidebar />
    {#key tab.id}
      <main class="panes" class:split={tab.panes.length > 1}>
        {#each tab.panes as p, i (p.id)}
          <Pane pane={p} active={i === tab.active} onactivate={() => (tab.active = i)} />
        {/each}
      </main>
    {/key}
  </div>
</div>

{#if ui.quickLook}<QuickLook />{/if}
{#if ui.palette}<Palette />{/if}
{#if ui.menu}
  <div class="menu-catcher" onpointerdown={() => (ui.menu = null)} oncontextmenu={(e) => { e.preventDefault(); ui.menu = null; }} role="presentation"></div>
  <Menu items={ui.menu.items} x={ui.menu.x} y={ui.menu.y} onclose={() => (ui.menu = null)} />
{/if}
<OpsPanel />
<RadialConvert />
<DialogHost />
<Toasts />

<style>
  .app {
    height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--window-tint);
  }
  .body {
    flex: 1;
    display: flex;
    min-height: 0;
    padding: 0 10px 10px 0;
  }
  .panes {
    flex: 1;
    display: flex;
    gap: 8px;
    min-width: 0;
    animation: rise var(--t-mid) var(--ease-out);
  }
  .menu-catcher {
    position: fixed;
    inset: 0;
    z-index: 999;
  }
</style>
