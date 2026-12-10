<!-- Navigation, breadcrumb/address bar with autocomplete, search, view switch. -->
<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { ArrowLeft, ArrowRight, ArrowUp, ChevronRight, LayoutGrid, List, PanelRight, RotateCw, Search, ArrowDownUp } from "@lucide/svelte";
  import { api } from "../lib/ipc/api";
  import { HOME, loc, parse, segments, title } from "../lib/paths";
  import { settings } from "../lib/state/settings.svelte";
  import { activePane } from "../lib/state/tabs.svelte";
  import { openMenu, ui } from "../lib/state/ui.svelte";
  import { placeMenu } from "../lib/actions.svelte";
  import { activeCount } from "../lib/state/jobs.svelte";
  import { viewTransition } from "../lib/motion/motion";

  const pane = $derived(activePane());
  const l = $derived(parse(pane.location));

  // ---- address bar ----
  let editing = $state(false);
  let address = $state("");
  let suggestions = $state<string[]>([]);
  let sugIndex = $state(-1);
  let addrEl: HTMLInputElement | undefined = $state();

  function startEdit() {
    editing = true;
    address = pane.folder ?? "";
    suggestions = [];
    queueMicrotask(() => {
      addrEl?.focus();
      addrEl?.select();
    });
  }
  $effect(() => {
    const h = () => startEdit();
    window.addEventListener("cp:address", h);
    return () => window.removeEventListener("cp:address", h);
  });

  let sugTimer: ReturnType<typeof setTimeout>;
  function onAddrInput() {
    clearTimeout(sugTimer);
    sugIndex = -1;
    sugTimer = setTimeout(async () => (suggestions = address.includes("\\") ? await api.completePath(address).catch(() => []) : []), 60);
  }

  async function go(target = address.trim()) {
    editing = false;
    suggestions = [];
    if (!target) return;
    const expanded = target.replace(/%([^%]+)%/g, (_, v) => ui.known.find((k) => k.id === v.toLowerCase())?.path ?? `%${v}%`);
    const path = /^[a-z]:$/i.test(expanded) ? `${expanded}\\` : expanded;
    if (await api.pathExists(path)) pane.navigate(path);
    else pane.navigate(loc.search(target, null)); // not a path: search for it
  }

  function addrKey(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === "Enter") go(sugIndex >= 0 ? suggestions[sugIndex] : undefined);
    else if (e.key === "Escape") editing = false;
    else if (e.key === "ArrowDown" && suggestions.length) {
      e.preventDefault();
      sugIndex = (sugIndex + 1) % suggestions.length;
    } else if (e.key === "ArrowUp" && suggestions.length) {
      e.preventDefault();
      sugIndex = (sugIndex - 1 + suggestions.length) % suggestions.length;
    } else if (e.key === "Tab" && suggestions.length) {
      e.preventDefault();
      address = suggestions[Math.max(0, sugIndex)] + "\\";
      onAddrInput();
    }
  }

  // ---- search ----
  let query = $state("");
  let searchEl: HTMLInputElement | undefined = $state();
  let scopeAll = $state(false);
  let searchTimer: ReturnType<typeof setTimeout>;
  let searchOrigin: string | null = null;

  $effect(() => {
    const h = () => {
      searchEl?.focus();
      searchEl?.select();
    };
    window.addEventListener("cp:find", h);
    return () => window.removeEventListener("cp:find", h);
  });
  // Leaving a search view clears the box.
  $effect(() => {
    if (l.kind !== "search") {
      query = "";
      searchOrigin = null;
    }
  });

  function onSearch() {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
      const q = query.trim();
      if (!q) {
        if (searchOrigin) pane.navigate(searchOrigin, "replace");
        searchOrigin = null;
        return;
      }
      if (!searchOrigin) searchOrigin = l.kind === "search" ? (l.scope ?? HOME) : pane.location;
      const scope = scopeAll ? null : parse(searchOrigin).kind === "folder" ? searchOrigin : null;
      pane.navigate(loc.search(q, scope), parse(pane.location).kind === "search" ? "replace" : "push");
    }, 70);
  }

  function searchKey(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === "Escape") {
      query = "";
      onSearch();
      searchEl?.blur();
    } else if (e.key === "ArrowDown" || e.key === "Enter") {
      searchEl?.blur();
      if (pane.visible.length && !pane.focus) pane.select(pane.visible[0].path);
    }
  }

  function setView(v: "details" | "grid") {
    if (pane.view !== v) viewTransition("fade", () => { pane.view = v; });
  }

  const crumbs = $derived(pane.folder ? segments(pane.folder) : []);
  const busy = $derived(activeCount());
</script>

<div class="toolbar">
  <div class="nav">
    <button class="btn ghost icon-btn" disabled={!pane.canBack} title={t("Back (Alt+←)")} onclick={() => pane.back()}><ArrowLeft size={16} /></button>
    <button class="btn ghost icon-btn" disabled={!pane.canForward} title={t("Forward (Alt+→)")} onclick={() => pane.forward()}><ArrowRight size={16} /></button>
    <button class="btn ghost icon-btn" disabled={!pane.folder} title={t("Up (Alt+↑)")} onclick={() => pane.up()}><ArrowUp size={16} /></button>
    <button class="btn ghost icon-btn" title={t("Refresh (F5)")} onclick={() => pane.refresh()}><RotateCw size={15} /></button>
  </div>

  <div class="address" class:editing>
    {#if editing}
      <input
        bind:this={addrEl}
        class="addr-input"
        bind:value={address}
        oninput={onAddrInput}
        onkeydown={addrKey}
        onblur={() => setTimeout(() => (editing = false), 120)}
        spellcheck="false"
        placeholder={t("Type a path, %downloads%, or anything to search")}
      />
      {#if suggestions.length}
        <div class="suggest glass-float">
          {#each suggestions as s, i}
            <button class:on={i === sugIndex} onmousedown={(e) => { e.preventDefault(); go(s); }}>{s}</button>
          {/each}
        </div>
      {/if}
    {:else}
      <div class="crumbs" role="navigation">
        {#if !pane.folder}
          <button class="crumb">{title(pane.location)}</button>
        {/if}
        {#each crumbs as c, i (c.path)}
          {#if i > 0}<ChevronRight size={13} class="faint" />{/if}
          <button class="crumb" class:last={i === crumbs.length - 1} data-drop={c.path} onclick={() => pane.navigate(c.path, "up")} oncontextmenu={(e) => { e.preventDefault(); openMenu(e, placeMenu(c.path)); }}>{c.name}</button>
        {/each}
        <div class="filler" onclick={startEdit} role="presentation"></div>
      </div>
    {/if}
  </div>

  <div class="search" class:on={!!query}>
    <Search size={14} class="faint" />
    <input
      bind:this={searchEl}
      bind:value={query}
      oninput={onSearch}
      onkeydown={searchKey}
      spellcheck="false"
      placeholder={scopeAll || !pane.folder ? t("Search everywhere") : t("Search {place}", { place: title(pane.location) })}
    />
    <button class="scope" class:all={scopeAll} title={t("Search this folder / everywhere")} onclick={() => { scopeAll = !scopeAll; if (query) onSearch(); }}>
      {scopeAll ? t("All") : t("Here")}
    </button>
  </div>

  <!-- Labeled, so every control says what it does. -->
  <div class="seg" role="radiogroup" aria-label={t("View")}>
    <i class="thumb" style:transform="translateX({pane.view === 'grid' ? 100 : 0}%)"></i>
    <button class:on={pane.view === "details"} role="radio" aria-checked={pane.view === "details"} title={t("Ctrl+1")} onclick={() => setView("details")}><List size={15} /> {t("List")}</button>
    <button class:on={pane.view === "grid"} role="radio" aria-checked={pane.view === "grid"} title={t("Ctrl+2")} onclick={() => setView("grid")}><LayoutGrid size={14} /> {t("Grid")}</button>
  </div>
  <button class="toggle" class:on={settings.previewPane} aria-pressed={settings.previewPane} title={t("Alt+P")} onclick={() => (settings.previewPane = !settings.previewPane)}><PanelRight size={15} /> {t("Preview")}</button>
  {#if busy}
    <button class="toggle busy" class:on={ui.opsOpen} onclick={() => (ui.opsOpen = !ui.opsOpen)}><ArrowDownUp size={14} /> {busy} running</button>
  {/if}
</div>

<style>
  .toolbar {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 4px 12px 10px 10px;
    flex: none;
  }
  .nav {
    display: flex;
    gap: 2px;
  }
  .nav :global(.btn) {
    background: transparent;
    width: 32px;
    height: 32px;
    border-radius: 8px;
  }
  .nav :global(.btn:hover) {
    background: var(--glass-hover);
  }
  .seg {
    position: relative;
    display: grid;
    grid-template-columns: 1fr 1fr;
    padding: 3px;
    border-radius: 10px;
    background: var(--track);
  }
  .seg .thumb {
    position: absolute;
    z-index: 0;
    top: 3px;
    bottom: 3px;
    left: 3px;
    width: calc(50% - 3px);
    border-radius: 8px;
    background: var(--surface);
    box-shadow: 0 1px 3px rgb(0 0 0 / 0.12);
    transition: transform var(--t-slow) var(--ease-spring);
  }
  .seg button,
  .toggle {
    all: unset;
    position: relative;
    z-index: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 28px;
    padding: 0 12px;
    min-width: 44px;
    border-radius: 8px;
    font-size: 12.5px;
    color: var(--text-2);
    white-space: nowrap;
    transition: background var(--t-fast), color var(--t-fast), transform var(--t-mid) var(--ease-spring);
  }
  .seg button.on {
    color: var(--text);
    font-weight: 600;
  }
  .toggle {
    height: 34px;
  }
  .toggle:hover {
    color: var(--text);
    background: var(--glass-hover);
  }
  .seg button:active,
  .toggle:active {
    transform: scale(0.96);
  }
  .toggle.on {
    color: var(--accent);
    background: var(--sel);
    font-weight: 600;
  }
  .toggle.busy:not(.on) {
    color: var(--accent);
    font-weight: 600;
  }
  .address {
    position: relative;
    flex: 1;
    height: 34px;
    border-radius: 10px;
    background: var(--surface);
    display: flex;
    align-items: center;
    min-width: 0;
    padding: 0 6px;
    transition: box-shadow var(--t-fast);
  }
  .address.editing {
    box-shadow: 0 0 0 2px rgb(var(--accent-rgb) / 0.55);
  }
  .crumbs {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 1px;
    min-width: 0;
    overflow: hidden;
    height: 100%;
  }
  .crumb {
    all: unset;
    padding: 3px 8px;
    border-radius: 6px;
    white-space: nowrap;
    color: var(--text-2);
    transition: background var(--t-fast);
  }
  .crumb:hover {
    background: var(--glass-hover);
    color: var(--text);
  }
  .crumb.last {
    color: var(--text);
    font-weight: 600;
  }
  .filler {
    flex: 1;
    height: 100%;
  }
  .addr-input {
    all: unset;
    flex: 1;
    padding: 0 8px;
    user-select: text;
  }
  .suggest {
    position: absolute;
    left: 0;
    right: 0;
    top: 40px;
    z-index: 50;
    padding: 4px;
    border-radius: var(--r-m);
    display: flex;
    flex-direction: column;
    animation: rise var(--t-mid) var(--ease-spring);
  }
  .suggest button {
    all: unset;
    padding: 6px 10px;
    border-radius: 8px;
  }
  .suggest button:hover,
  .suggest button.on {
    background: var(--sel);
  }
  .search {
    width: 280px;
    height: 34px;
    border-radius: 10px;
    background: var(--surface);
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 4px 0 12px;
    transition: width var(--t-slow) var(--ease-spring), box-shadow var(--t-fast);
  }
  .search:focus-within,
  .search.on {
    width: 380px;
    box-shadow: 0 0 0 2px rgb(var(--accent-rgb) / 0.55);
  }
  .search input {
    all: unset;
    flex: 1;
    min-width: 0;
    user-select: text;
  }
  .scope {
    all: unset;
    font-size: 11px;
    padding: 3px 8px;
    border-radius: 999px;
    background: var(--glass-press);
    color: var(--text-2);
  }
  .scope.all {
    background: var(--accent);
    color: var(--on-accent);
  }
</style>
