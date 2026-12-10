<!-- One pane: the right view for its location, empty/error states, status bar, preview pane. -->
<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { FolderX, Loader, SearchX, Zap } from "@lucide/svelte";
  import { size } from "../lib/format";
  import { slideRight } from "../lib/motion/motion";
  import { api } from "../lib/ipc/api";
  import { parse } from "../lib/paths";
  import { settings } from "../lib/state/settings.svelte";
  import type { Pane } from "../lib/state/tabs.svelte";
  import { errorToast, ui } from "../lib/state/ui.svelte";
  import FileView from "./FileView.svelte";
  import PreviewPane from "./PreviewPane.svelte";
  import DupesView from "./views/DupesView.svelte";
  import HomeView from "./views/HomeView.svelte";
  import TrashView from "./views/TrashView.svelte";
  import UsageView from "./views/UsageView.svelte";

  let { pane, active, onactivate }: { pane: Pane; active: boolean; onactivate: () => void } = $props();

  const l = $derived(parse(pane.location));
  const sel = $derived(pane.selectedItems);
  const selBytes = $derived(sel.reduce((a, i) => a + (i.isDir ? 0 : i.size), 0));
  const focused = $derived(pane.visible.find((i) => i.path === pane.focus) ?? sel[0] ?? null);
  const indexing = $derived(ui.index && ui.index.state !== "ready");

  async function speedUp() {
    try {
      await api.installIndexer();
    } catch (e) {
      errorToast(e);
    }
  }
</script>

<section class="pane glass" class:active onpointerdowncapture={onactivate} aria-label={pane.title}>
  <div class="main">
    <div class="content">
      <!-- Typing a search must not re-mount the view on every key. -->
      {#key l.kind === "search" ? "search" : pane.location}
        <div class="navin" data-dir={pane.navDir}>
        {#if l.kind === "home"}
          <HomeView {pane} />
        {:else if l.kind === "trash"}
          <TrashView />
        {:else if l.kind === "usage"}
          <UsageView {pane} root={l.root} />
        {:else if l.kind === "dupes"}
          <DupesView {pane} root={l.root} />
        {:else if pane.error}
          <div class="state">
            <FolderX size={44} strokeWidth={1.3} />
            <b>{t("Can't open this location")}</b>
            <span class="faint">{pane.error}</span>
            <button class="btn" onclick={() => pane.refresh()}>{t("Try again")}</button>
          </div>
        {:else}
          {#if l.kind === "search" && pane.searchInfo?.error}
            <div class="banner error">{pane.searchInfo.error}</div>
          {/if}
          {#if l.kind === "search" && indexing}
            <div class="banner">
              <Loader size={14} class="spin" /> {t("Indexing {drive}… results may be incomplete.", { drive: ui.index?.building ?? "" })}
              {#if ui.index && !ui.index.serviceAvailable}
                <button class="btn ghost" onclick={speedUp}><Zap size={13} /> {t("Make indexing instant (one-time admin)")}</button>
              {/if}
            </div>
          {/if}
          <FileView {pane} {active} />
          {#if !pane.loading && !pane.visible.length}
            <div class="state overlay">
              {#if l.kind === "search"}
                <SearchX size={40} strokeWidth={1.3} /><b>{t("No matches")}</b><span class="faint">{t("Try fewer words, or")} <kbd>*.ext</kbd>, <kbd>size:&gt;10mb</kbd>, <kbd>dm:week</kbd></span>
              {:else}
                <span class="faint">{t("This folder is empty")}</span>
              {/if}
            </div>
          {/if}
        {/if}
        </div>
      {/key}
    </div>

    {#if settings.previewPane && (l.kind === "folder" || l.kind === "search")}
      <div class="sidewrap" in:slideRight><PreviewPane item={focused} {pane} /></div>
    {/if}
  </div>

  <footer class="status">
    {#if pane.loading}<Loader size={12} class="spin" />{/if}
    {#if l.kind === "folder" || l.kind === "search"}
      <span>{t("{n} items", { n: pane.visible.length })}</span>
      {#if sel.length}<span class="muted">· {t("{n} selected", { n: sel.length })}{selBytes ? ` · ${size(selBytes)}` : ""}</span>{/if}
      {#if pane.searchInfo}<span class="faint">· {t("{n} matches in {ms} ms", { n: pane.searchInfo.total, ms: pane.searchInfo.ms.toFixed(1) })}</span>{/if}
    {/if}
    <span class="grow"></span>
    {#if ui.index}
      <span class="faint" title={t("Search index: {src}", { src: ui.index.source })}>{t("{n} files indexed", { n: ui.index.files })}</span>
    {/if}
  </footer>
</section>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    flex: 1;
    overflow: hidden;
    border-radius: var(--r-l);
    transition: box-shadow var(--t-mid), border-color var(--t-mid);
    animation: pane-in var(--t-slow) var(--ease-spring) both;
  }
  @keyframes pane-in {
    from {
      opacity: 0;
      transform: scale(0.985);
    }
  }
  :global(.split) .pane.active {
    box-shadow: 0 0 0 2px rgb(var(--accent-rgb) / 0.5);
  }
  .main {
    flex: 1;
    display: flex;
    min-height: 0;
  }
  .navin {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    animation: nav-fade 160ms var(--ease-out) both;
  }
  .navin[data-dir="forward"] {
    animation: nav-fwd 240ms var(--ease-out) both;
  }
  .navin[data-dir="back"] {
    animation: nav-back 240ms var(--ease-out) both;
  }
  @keyframes nav-fade {
    from {
      opacity: 0;
    }
  }
  @keyframes nav-fwd {
    from {
      opacity: 0;
      transform: translateX(16px);
    }
  }
  @keyframes nav-back {
    from {
      opacity: 0;
      transform: translateX(-16px);
    }
  }
  .content {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .sidewrap {
    display: flex;
    min-height: 0;
  }
  .state {
    margin: auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 24px;
    text-align: center;
    color: var(--text-2);
  }
  .state.overlay {
    position: absolute;
    inset: 40px 0 0;
    pointer-events: none;
  }
  .banner {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    font-size: 12px;
    background: rgb(var(--accent-rgb) / 0.1);
    border-bottom: 1px solid var(--stroke);
  }
  .banner.error {
    background: rgb(229 72 77 / 0.12);
  }
  .status {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 14px;
    font-size: 12px;
    border-top: 1px solid var(--stroke);
    flex: none;
  }
  .grow {
    flex: 1;
  }
  :global(.spin) {
    animation: spin 0.9s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
