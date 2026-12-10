<!-- Right-side details: the file itself on top, facts and actions below. -->
<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { Copy, ExternalLink, Eye, FolderOpen } from "@lucide/svelte";
  import { dateFull, kindLabel, size } from "../lib/format";
  import { api } from "../lib/ipc/api";
  import type { Item } from "../lib/ipc/types";
  import { parent } from "../lib/paths";
  import type { Pane } from "../lib/state/tabs.svelte";
  import { toast, ui } from "../lib/state/ui.svelte";
  import FileIcon from "./FileIcon.svelte";
  import Preview from "./Preview.svelte";

  let { item, pane }: { item: Item | null; pane: Pane } = $props();

  let dims = $state<{ width: number; height: number } | null>(null);
  $effect(() => {
    dims = null;
    const it = item;
    if (it?.kind === "image" && !it.offline) api.imageInfo(it.path).then((d) => item === it && (dims = d)).catch(() => {});
  });

  const visual = $derived(!!item && !item.isDir && !item.offline && ["image", "video", "audio", "pdf", "code", "text", "font", "archive"].includes(item.kind));

  function copyPath() {
    if (!item) return;
    void navigator.clipboard.writeText(item.path);
    toast("Path copied", { ttl: 1400 });
  }
</script>

<aside class="side">
  {#if item}
    {#key item.path}
      <div class="stage" class:tall={item.kind === "pdf" || item.kind === "code" || item.kind === "text" || item.kind === "archive"}>
        {#if visual}
          <Preview {item} compact />
        {:else}
          <div class="iconbox"><FileIcon {item} size={88} thumb /></div>
        {/if}
      </div>

      <div class="info">
        <h3 title={item.name}>{item.name}</h3>
        <span class="kind">{kindLabel(item.kind, item.name)}</span>

        <dl>
          {#if !item.isDir}<dt>{t("Size")}</dt><dd>{size(item.size)}</dd>{/if}
          {#if dims}<dt>{t("Dimensions")}</dt><dd>{dims.width} × {dims.height}</dd>{/if}
          <dt>{t("Modified")}</dt><dd>{dateFull(item.modified)}</dd>
          <dt>{t("Created")}</dt><dd>{dateFull(item.created)}</dd>
          {#if !pane.folder}
            <dt>{t("Folder")}</dt>
            <dd><button class="link" onclick={() => { const d = parent(item!.path); if (d) pane.navigate(d, "push", item!.path); }}>{parent(item.path)}</button></dd>
          {/if}
        </dl>

        <div class="actions">
          <button class="btn primary" onclick={() => (item!.isDir ? pane.navigate(item!.path) : api.open(item!.path))}>
            {#if item.isDir}<FolderOpen size={14} />{:else}<ExternalLink size={14} />{/if} Open
          </button>
          {#if !item.isDir}<button class="btn" title={t("Quick Look (Space)")} onclick={() => (ui.quickLook = true)}><Eye size={14} /></button>{/if}
          <button class="btn" title={t("Copy path")} onclick={copyPath}><Copy size={14} /></button>
        </div>
      </div>
    {/key}
  {:else}
    <div class="empty">
      <Eye size={28} strokeWidth={1.4} />
      <span>{t("Select a file to see it here")}</span>
    </div>
  {/if}
</aside>

<style>
  .side {
    width: 320px;
    flex: none;
    border-left: 1px solid var(--stroke);
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow-y: auto;
  }
  .stage {
    margin: 12px 12px 0;
    height: 240px;
    flex: none;
    border-radius: 14px;
    background: var(--surface-2);
    overflow: hidden;
    display: flex;
    animation: fade-in var(--t-mid) var(--ease-out) both;
  }
  .stage.tall {
    height: 340px;
  }
  .stage :global(.preview) {
    flex: 1;
  }
  .iconbox {
    flex: 1;
    display: grid;
    place-items: center;
  }
  @keyframes fade-in {
    from {
      opacity: 0;
      transform: scale(0.985);
    }
  }
  .info {
    padding: 14px 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    animation: fade-in var(--t-mid) var(--ease-out) both;
    animation-delay: 40ms;
  }
  h3 {
    margin: 0;
    font: 600 15px/1.35 var(--font-display);
    word-break: break-word;
    user-select: text;
  }
  .kind {
    font-size: 12px;
    color: var(--text-3);
  }
  dl {
    display: grid;
    grid-template-columns: 84px 1fr;
    gap: 7px 10px;
    margin: 14px 0 16px;
    font-size: 12.5px;
  }
  dt {
    color: var(--text-3);
  }
  dd {
    margin: 0;
    color: var(--text);
    font-variant-numeric: tabular-nums;
    word-break: break-word;
  }
  .link {
    all: unset;
    color: var(--accent);
    word-break: break-all;
  }
  .link:hover {
    text-decoration: underline;
  }
  .actions {
    display: flex;
    gap: 6px;
  }
  .actions .primary {
    flex: 1;
  }
  .empty {
    margin: auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    color: var(--text-3);
    font-size: 12.5px;
  }
</style>
