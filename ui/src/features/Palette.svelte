<!--
  Ctrl+K: commands. Ctrl+Alt+Space (global, even from other apps) or Ctrl+Shift+F:
  instant search across every drive. Prefix ">" switches to commands.
-->
<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { CornerDownLeft, Search } from "@lucide/svelte";
  import { actions } from "../lib/actions.svelte";
  import { api } from "../lib/ipc/api";
  import type { Hit } from "../lib/ipc/types";
  import { pop, fade } from "../lib/motion/motion";
  import { parent } from "../lib/paths";
  import { activePane, newTab } from "../lib/state/tabs.svelte";
  import { ui } from "../lib/state/ui.svelte";
  import { size } from "../lib/format";
  import FileIcon from "./FileIcon.svelte";

  let input: HTMLInputElement | undefined = $state();
  let q = $state(ui.palette?.query ?? "");
  let hits = $state<Hit[]>([]);
  let total = $state(0);
  let ms = $state(0);
  let index = $state(0);
  let listEl: HTMLDivElement | undefined = $state();

  const commandMode = $derived(ui.palette?.mode === "commands" || q.startsWith(">"));
  const cq = $derived(q.replace(/^>/, "").trim().toLowerCase());
  const cmds = $derived(actions.filter((a) => (a.when?.() ?? true) && fuzzy(a.label.toLowerCase(), cq)).slice(0, 40));
  const count = $derived(commandMode ? cmds.length : hits.length);

  function fuzzy(s: string, p: string) {
    let i = 0;
    for (const c of s) if (c === p[i]) i++;
    return i === p.length;
  }

  $effect(() => queueMicrotask(() => input?.focus()));

  let seq = 0;
  $effect(() => {
    const query = q;
    if (commandMode) return;
    index = 0;
    if (!query.trim()) {
      hits = [];
      total = 0;
      return;
    }
    const my = ++seq;
    const t = setTimeout(async () => {
      const r = await api.search(query, null, "relevance", 0, 60).catch(() => null);
      if (r && my === seq) {
        hits = r.hits;
        total = r.total;
        ms = r.elapsedMs;
      }
    }, 40);
    return () => clearTimeout(t);
  });

  $effect(() => {
    listEl?.querySelector(`[data-i="${index}"]`)?.scrollIntoView({ block: "nearest" });
  });

  function close() {
    ui.palette = null;
  }

  function choose(i: number, reveal = false) {
    close();
    if (commandMode) return void cmds[i]?.run();
    const h = hits[i];
    if (!h) return;
    const p = activePane();
    if (h.isDir && !reveal) p.navigate(h.path);
    else if (reveal || h.isDir) {
      const d = parent(h.path);
      if (d) p.navigate(d, "push", h.path);
    } else void api.open(h.path);
  }

  function key(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === "Escape") close();
    else if (e.key === "ArrowDown") {
      e.preventDefault();
      index = Math.min(count - 1, index + 1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      index = Math.max(0, index - 1);
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (!commandMode && e.altKey && hits[index]?.isDir) {
        close();
        newTab(hits[index].path);
      } else choose(index, e.ctrlKey);
    }
  }
</script>

<div class="scrim" transition:fade onpointerdown={close} role="presentation"></div>
<div class="palette glass-float" transition:pop={{ origin: "top center", duration: 280 }} role="dialog" aria-label={t("Command palette")}>
  <div class="inputrow">
    <Search size={18} class="faint" />
    <input bind:this={input} bind:value={q} onkeydown={key} spellcheck="false" placeholder={commandMode ? t("Type a command…") : t("Search every file on this PC…  (> for commands)")} />
    {#if !commandMode && q}<span class="faint mono">{total.toLocaleString()} · {ms.toFixed(1)} ms</span>{/if}
  </div>
  <div class="list" bind:this={listEl}>
    {#if commandMode}
      {#each cmds as a, i (a.id)}
        <button class="row" class:on={i === index} data-i={i} onmouseenter={() => (index = i)} onclick={() => choose(i)}>
          <span class="ic">{#if a.icon}<a.icon size={16} />{/if}</span>
          <span class="name">{t(a.label)}</span>
          {#if a.keys}<kbd>{a.keys}</kbd>{/if}
        </button>
      {/each}
    {:else}
      {#each hits as h, i (h.path)}
        <button class="row" class:on={i === index} data-i={i} onmouseenter={() => (index = i)} onclick={() => choose(i)}>
          <FileIcon item={h} size={20} />
          <span class="name ellipsis">{h.name}</span>
          <span class="path ellipsis faint">{parent(h.path)}</span>
          <span class="mono faint">{h.isDir ? "" : size(h.size)}</span>
        </button>
      {/each}
      {#if q && !hits.length}<div class="empty faint">{t("No matches")}</div>{/if}
    {/if}
  </div>
  <div class="hint faint">
    <span><CornerDownLeft size={11} /> {t("open")}</span>
    {#if !commandMode}<span><kbd>Ctrl</kbd>+<CornerDownLeft size={11} /> {t("show in folder")}</span><span><kbd>Alt</kbd>+<CornerDownLeft size={11} /> {t("new tab")}</span>{/if}
    <span><kbd>Esc</kbd> {t("close")}</span>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 700;
    background: var(--scrim);
  }
  .palette {
    position: fixed;
    z-index: 701;
    top: 12vh;
    left: 50%;
    width: min(720px, 92vw);
    margin-left: min(-360px, -46vw);
    border-radius: 18px;
    display: flex;
    flex-direction: column;
    max-height: 68vh;
  }
  .inputrow {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 18px;
    height: 56px;
    border-bottom: 1px solid var(--stroke);
  }
  .inputrow input {
    all: unset;
    flex: 1;
    font-size: 17px;
    font-family: var(--font-display);
    user-select: text;
  }
  .list {
    overflow-y: auto;
    padding: 6px;
  }
  .row {
    all: unset;
    display: flex;
    align-items: center;
    gap: 12px;
    width: calc(100% - 20px);
    height: 38px;
    padding: 0 10px;
    border-radius: 10px;
  }
  .row.on {
    background: var(--sel);
  }
  .ic {
    width: 20px;
    display: grid;
    place-items: center;
    color: var(--text-2);
  }
  .name {
    flex: 0 1 auto;
    min-width: 0;
  }
  .path {
    flex: 1;
    min-width: 0;
    font-size: 12px;
  }
  .row .name:last-child,
  .row kbd {
    margin-left: auto;
  }
  .empty {
    padding: 20px;
    text-align: center;
  }
  .hint {
    display: flex;
    gap: 16px;
    padding: 8px 18px;
    border-top: 1px solid var(--stroke);
    font-size: 11px;
  }
  .hint span {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
</style>
