<!-- Space: preview the focused file over the window; arrows move through the folder. -->
<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { ExternalLink, FolderOpen, PackageOpen, X } from "@lucide/svelte";
  import { api } from "../lib/ipc/api";
  import { fade, zoom } from "../lib/motion/motion";
  import { parent } from "../lib/paths";
  import { runTask } from "../lib/state/jobs.svelte";
  import { activePane } from "../lib/state/tabs.svelte";
  import { ui } from "../lib/state/ui.svelte";
  import Preview from "./Preview.svelte";

  const pane = $derived(activePane());
  const item = $derived(pane.visible.find((i) => i.path === pane.focus) ?? pane.selectedItems[0] ?? null);

  $effect(() => {
    if (!item) ui.quickLook = false;
  });

  function key(e: KeyboardEvent) {
    if (e.key === " " || e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      ui.quickLook = false;
    } else if (["ArrowDown", "ArrowRight"].includes(e.key)) {
      e.preventDefault();
      e.stopPropagation();
      pane.moveFocus(1);
    } else if (["ArrowUp", "ArrowLeft"].includes(e.key)) {
      e.preventDefault();
      e.stopPropagation();
      pane.moveFocus(-1);
    } else if (e.key === "Enter" && item) {
      e.preventDefault();
      e.stopPropagation();
      ui.quickLook = false;
      if (item.kind === "archive") runTask(`Extract ${item.name}`, () => api.extract(item.path));
      else if (item.isDir) pane.navigate(item.path);
      else void api.open(item.path);
    }
  }
</script>

<svelte:window onkeydowncapture={key} />

{#if item}
  <div class="scrim" transition:fade onpointerdown={() => (ui.quickLook = false)} role="presentation"></div>
  <div class="ql glass-float" transition:zoom role="dialog" aria-label="Quick Look: {item.name}">
    <div class="bar">
      <span class="title ellipsis">{item.name}</span>
      {#if item.kind === "archive"}
        <button class="btn ghost" onclick={() => { ui.quickLook = false; runTask(`Extract ${item.name}`, () => api.extract(item.path)); }}><PackageOpen size={14} /> {t("Extract")}</button>
      {/if}
      {#if !pane.folder}
        <button class="btn ghost" onclick={() => { ui.quickLook = false; const d = parent(item.path); if (d) pane.navigate(d, "push", item.path); }}><FolderOpen size={14} /> {t("Show in folder")}</button>
      {/if}
      <button class="btn ghost" onclick={() => api.open(item.path)}><ExternalLink size={14} /> {t("Open")}</button>
      <button class="btn ghost icon-btn" aria-label={t("Close")} onclick={() => (ui.quickLook = false)}><X size={15} /></button>
    </div>
    <div class="body">
      {#key item.path}<Preview {item} />{/key}
    </div>
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 600;
    background: var(--scrim);
    backdrop-filter: blur(2px);
  }
  .ql {
    position: fixed;
    z-index: 601;
    inset: 6vh 8vw;
    border-radius: 20px;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 8px 8px 8px 18px;
    border-bottom: 1px solid var(--stroke);
  }
  .title {
    flex: 1;
    font: 600 14px var(--font-display);
  }
  .body {
    flex: 1;
    min-height: 0;
  }
</style>
