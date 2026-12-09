<!-- Disk space: squarified treemap of a folder; click a block to zoom in. -->
<script lang="ts">
  import { ArrowUp, FolderOpen } from "@lucide/svelte";
  import { size } from "../../lib/format";
  import { api } from "../../lib/ipc/api";
  import type { UsageNode } from "../../lib/ipc/types";
  import { runTask, jobs } from "../../lib/state/jobs.svelte";
  import type { Pane } from "../../lib/state/tabs.svelte";
  import { loc, parent } from "../../lib/paths";

  let { pane, root }: { pane: Pane; root: string } = $props();
  let tree = $state<UsageNode | null>(null);
  let path = $state<UsageNode[]>([]);
  let taskId = $state(-1);
  let w = $state(0);
  let h = $state(0);

  $effect(() => {
    const r = root;
    tree = null;
    path = [];
    void runTask<UsageNode>(`Analyze ${r}`, () => api.diskUsage(r, 4), (t) => {
      tree = t;
      path = [t];
    }).then((id) => (taskId = id));
    return () => api.cancelTask(taskId);
  });

  const progress = $derived(jobs.tasks.find((t) => t.id === taskId)?.progress);
  const node = $derived(path.at(-1) ?? null);

  type Rect = { n: UsageNode; x: number; y: number; w: number; h: number };

  /** Squarified treemap (Bruls et al.): rows that keep blocks close to square. */
  function squarify(nodes: UsageNode[], x: number, y: number, W: number, H: number): Rect[] {
    const total = nodes.reduce((a, n) => a + n.size, 0);
    if (!total || W <= 0 || H <= 0) return [];
    const scale = (W * H) / total;
    const items = nodes.filter((n) => n.size > 0).map((n) => ({ n, a: n.size * scale }));
    const out: Rect[] = [];
    let row: typeof items = [];
    const worst = (r: typeof items, side: number) => {
      const s = r.reduce((a, i) => a + i.a, 0);
      const mx = Math.max(...r.map((i) => i.a));
      const mn = Math.min(...r.map((i) => i.a));
      return Math.max((side * side * mx) / (s * s), (s * s) / (side * side * mn));
    };
    const layout = (r: typeof items) => {
      const s = r.reduce((a, i) => a + i.a, 0);
      if (W >= H) {
        const cw = s / H;
        let cy = y;
        for (const i of r) {
          out.push({ n: i.n, x, y: cy, w: cw, h: i.a / cw });
          cy += i.a / cw;
        }
        x += cw;
        W -= cw;
      } else {
        const ch = s / W;
        let cx = x;
        for (const i of r) {
          out.push({ n: i.n, x: cx, y, w: i.a / ch, h: ch });
          cx += i.a / ch;
        }
        y += ch;
        H -= ch;
      }
    };
    for (const it of items) {
      const side = Math.min(W, H);
      if (!row.length || worst([...row, it], side) <= worst(row, side)) row.push(it);
      else {
        layout(row);
        row = [it];
      }
    }
    if (row.length) layout(row);
    return out;
  }

  const rects = $derived(node ? squarify(node.children, 0, 0, w, h) : []);
  const hue = (i: number) => (i * 47 + 200) % 360;
</script>

<div class="usage" style="view-transition-name: pane-content">
  <div class="bar">
    <button class="btn icon-btn" disabled={path.length <= 1 && !parent(root)} title="Up" onclick={() => (path.length > 1 ? (path = path.slice(0, -1)) : pane.navigate(loc.usage(parent(root)!), "replace"))}><ArrowUp size={15} /></button>
    <div class="crumbs ellipsis">
      {#each path as p, i}
        <button class="crumb" onclick={() => (path = path.slice(0, i + 1))}>{p.name}</button>{#if i < path.length - 1}<span class="faint">›</span>{/if}
      {/each}
    </div>
    {#if node}<span class="mono muted">{size(node.size)} · {node.files.toLocaleString()} files</span>{/if}
    <button class="btn" disabled={!node} onclick={() => node && pane.navigate(node.path)}><FolderOpen size={14} /> Open</button>
  </div>
  <div class="map" bind:clientWidth={w} bind:clientHeight={h}>
    {#if !tree}
      <div class="scan">
        <div class="progress indeterminate"><i></i></div>
        <p class="faint">Scanning {progress ? `${progress.done.toLocaleString()} items… ${progress.message}` : "…"}</p>
      </div>
    {:else}
      {#each rects as r, i (r.n.path + r.n.name)}
        <button
          class="block"
          class:file={!r.n.isDir}
          style:left="{r.x}px"
          style:top="{r.y}px"
          style:width="{r.w}px"
          style:height="{r.h}px"
          style:--h={hue(i)}
          title="{r.n.name} — {size(r.n.size)}"
          onclick={() => r.n.isDir && r.n.children.length && (path = [...path, r.n])}
          ondblclick={() => r.n.path && pane.navigate(r.n.isDir ? r.n.path : parent(r.n.path)!, "push", r.n.isDir ? undefined : r.n.path)}
        >
          {#if r.w > 70 && r.h > 34}
            <b class="ellipsis">{r.n.name}</b>
            <span class="mono">{size(r.n.size)}</span>
          {/if}
        </button>
      {/each}
    {/if}
  </div>
</div>

<style>
  .usage {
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
  .crumbs {
    flex: 1;
    display: flex;
    gap: 4px;
    align-items: center;
  }
  .crumb {
    all: unset;
    padding: 2px 6px;
    border-radius: 6px;
  }
  .crumb:hover {
    background: var(--glass-hover);
  }
  .map {
    position: relative;
    flex: 1;
    margin: 10px;
    overflow: hidden;
    border-radius: var(--r-m);
  }
  .block {
    all: unset;
    position: absolute;
    box-sizing: border-box;
    padding: 6px 8px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    overflow: hidden;
    border: 2px solid transparent;
    background-clip: padding-box;
    border-radius: 8px;
    background-color: hsl(var(--h) 70% 55% / 0.32);
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.25);
    font-size: 12px;
    transition: left var(--t-slow) var(--ease-spring), top var(--t-slow) var(--ease-spring), width var(--t-slow) var(--ease-spring), height var(--t-slow) var(--ease-spring), filter var(--t-fast);
  }
  .block.file {
    background-color: hsl(var(--h) 20% 55% / 0.22);
  }
  .block:hover {
    filter: brightness(1.15);
  }
  .scan {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
    align-items: center;
    justify-content: center;
  }
  .scan .progress {
    width: 240px;
  }
</style>
