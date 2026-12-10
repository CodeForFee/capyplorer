<!-- Duplicate finder: groups of identical files, biggest waste first. -->
<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { Trash2 } from "@lucide/svelte";
  import { untrack } from "svelte";
  import { size } from "../../lib/format";
  import { api } from "../../lib/ipc/api";
  import type { DupGroup } from "../../lib/ipc/types";
  import { jobs, runTask, submit } from "../../lib/state/jobs.svelte";
  import type { Pane } from "../../lib/state/tabs.svelte";
  import { baseName, parent } from "../../lib/paths";
  import FileIcon from "../FileIcon.svelte";

  let { pane, root }: { pane: Pane; root: string } = $props();
  let groups = $state<DupGroup[] | null>(null);
  let marked = $state<Set<string>>(new Set());
  let taskId = $state(-1);
  let minKb = $state(1);

  function scan() {
    groups = null;
    marked = new Set();
    void runTask<DupGroup[]>(t("Find duplicates in {name}", { name: baseName(root) }), () => api.findDuplicates([root], minKb * 1024), (g) => (groups = g), true).then((id) => (taskId = id));
  }
  $effect(() => {
    void root;
    untrack(scan);
    return () => api.cancelTask(taskId);
  });

  const progress = $derived(jobs.tasks.find((t) => t.id === taskId)?.progress);
  const waste = $derived((groups ?? []).reduce((a, g) => a + g.size * (g.paths.length - 1), 0));
  const markedBytes = $derived((groups ?? []).reduce((a, g) => a + g.paths.filter((p) => marked.has(p)).length * g.size, 0));

  /** Mark every copy except the first (shortest path) in each group. */
  function autoMark() {
    const m = new Set<string>();
    for (const g of groups ?? []) [...g.paths].sort((a, b) => a.length - b.length).slice(1).forEach((p) => m.add(p));
    marked = m;
  }

  function toggle(p: string) {
    const m = new Set(marked);
    if (m.has(p)) m.delete(p);
    else m.add(p);
    marked = m;
  }

  async function trashMarked() {
    if (!marked.size) return;
    await submit({ kind: "delete", sources: [...marked] });
    groups = (groups ?? []).map((g) => ({ ...g, paths: g.paths.filter((p) => !marked.has(p)) })).filter((g) => g.paths.length > 1);
    marked = new Set();
  }
</script>

<div class="dupes" style="view-transition-name: pane-content">
  <div class="bar">
    <label class="muted">{t("Min size")} <input class="field num" type="number" min="0" bind:value={minKb} /> {t("KB")}</label>
    <button class="btn" onclick={scan}>{t("Rescan")}</button>
    <button class="btn" disabled={!groups?.length} onclick={autoMark}>{t("Select extra copies")}</button>
    <span class="spacer"></span>
    {#if groups}<span class="muted">{t("{n} groups", { n: groups.length })} · <b>{size(waste)}</b> {t("reclaimable")}</span>{/if}
    <button class="btn primary" disabled={!marked.size} onclick={trashMarked}><Trash2 size={14} /> {t("Recycle {n} ({s})", { n: marked.size, s: size(markedBytes) })}</button>
  </div>
  <div class="body">
    {#if !groups}
      <div class="scan">
        <div class="progress" class:indeterminate={!progress?.total}><i style:width="{progress?.total ? (progress.done / progress.total) * 100 : 0}%"></i></div>
        <p class="faint">{progress?.message ?? "Scanning"} {progress ? progress.done.toLocaleString() : ""}</p>
      </div>
    {:else if !groups.length}
      <div class="scan faint">{t("No duplicates found 🎉")}</div>
    {:else}
      {#each groups.slice(0, 500) as g (g.paths[0])}
        <div class="group glass">
          <div class="ghead"><span class="mono">{size(g.size)}</span> × {g.paths.length} <span class="faint">· {t("{s} wasted", { s: size(g.size * (g.paths.length - 1)) })}</span></div>
          {#each g.paths as p (p)}
            <label class="prow" class:marked={marked.has(p)}>
              <input type="checkbox" checked={marked.has(p)} onchange={() => toggle(p)} />
              <FileIcon item={{ path: p, kind: "other", isDir: false, offline: false }} size={16} />
              <span class="ellipsis">{baseName(p)}</span>
              <button class="link faint ellipsis" onclick={(e) => { e.preventDefault(); pane.navigate(parent(p)!, "push", p); }}>{parent(p)}</button>
            </label>
          {/each}
        </div>
      {/each}
    {/if}
  </div>
</div>

<style>
  .dupes {
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    border-bottom: 1px solid var(--stroke);
  }
  .num {
    width: 72px;
    margin: 0 4px;
  }
  .spacer {
    flex: 1;
  }
  .body {
    flex: 1;
    overflow: auto;
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .group {
    padding: 8px 10px;
    border-radius: var(--r-m);
  }
  .ghead {
    padding: 2px 4px 6px;
  }
  .prow {
    display: grid;
    grid-template-columns: 18px 18px minmax(120px, auto) 1fr;
    gap: 8px;
    align-items: center;
    padding: 4px;
    border-radius: 6px;
  }
  .prow.marked {
    background: rgb(229 72 77 / 0.12);
  }
  .link {
    all: unset;
    text-align: left;
  }
  .link:hover {
    text-decoration: underline;
  }
  .scan {
    margin: auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
  }
  .scan .progress {
    width: 240px;
  }
</style>
