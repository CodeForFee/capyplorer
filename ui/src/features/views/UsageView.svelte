<!--
  Disk space. While scanning: a live counter of items and bytes.
  Then: a treemap (click a folder to zoom in) next to a ranked list of the largest items.
-->
<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { ArrowLeft, FolderOpen, RotateCw, X } from "@lucide/svelte";
  import { size } from "../../lib/format";
  import { api } from "../../lib/ipc/api";
  import type { UsageNode } from "../../lib/ipc/types";
  import { baseName, loc, parent } from "../../lib/paths";
  import { jobs, runTask } from "../../lib/state/jobs.svelte";
  import type { Pane } from "../../lib/state/tabs.svelte";
  import FileIcon from "../FileIcon.svelte";

  let { pane, root }: { pane: Pane; root: string } = $props();
  let tree = $state<UsageNode | null>(null);
  let path = $state<UsageNode[]>([]);
  let taskId = $state(-1);
  let failed = $state(false);
  let w = $state(0);
  let h = $state(0);
  let hover = $state<string | null>(null);

  function scan() {
    tree = null;
    path = [];
    failed = false;
    void runTask<UsageNode>(
      t("Analyze {name}", { name: root }),
      () => api.diskUsage(root, 4),
      (t) => {
        tree = t;
        path = [t];
      },
      true,
    ).then((id) => (taskId = id));
  }
  $effect(() => {
    void root;
    scan();
    return () => void api.cancelTask(taskId);
  });

  const task = $derived(jobs.tasks.find((t) => t.id === taskId));
  $effect(() => {
    if (task?.state === "failed") failed = true;
  });
  const node = $derived(path.at(-1) ?? null);
  const kids = $derived((node?.children ?? []).filter((c) => c.size > 0));

  type Rect = { n: UsageNode; x: number; y: number; w: number; h: number; i: number };

  /** Squarified treemap (Bruls et al.): rows that keep blocks close to square. */
  function squarify(nodes: UsageNode[], W: number, H: number): Rect[] {
    let x = 0;
    let y = 0;
    const total = nodes.reduce((a, n) => a + n.size, 0);
    if (!total || W <= 0 || H <= 0) return [];
    const scale = (W * H) / total;
    const items = nodes.map((n, i) => ({ n, i, a: n.size * scale }));
    const out: Rect[] = [];
    let row: typeof items = [];
    const worst = (r: typeof items, side: number) => {
      const s = r.reduce((a, it) => a + it.a, 0);
      const mx = Math.max(...r.map((it) => it.a));
      const mn = Math.min(...r.map((it) => it.a));
      return Math.max((side * side * mx) / (s * s), (s * s) / (side * side * mn));
    };
    const layout = (r: typeof items) => {
      const s = r.reduce((a, it) => a + it.a, 0);
      if (W >= H) {
        const cw = s / H;
        let cy = y;
        for (const it of r) {
          out.push({ n: it.n, i: it.i, x, y: cy, w: cw, h: it.a / cw });
          cy += it.a / cw;
        }
        x += cw;
        W -= cw;
      } else {
        const ch = s / W;
        let cx = x;
        for (const it of r) {
          out.push({ n: it.n, i: it.i, x: cx, y, w: it.a / ch, h: ch });
          cx += it.a / ch;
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

  // Slivers thinner than a few pixels say nothing; they stay in the list only.
  const rects = $derived(node ? squarify(kids, w, h).filter((r) => r.w >= 6 && r.h >= 6) : []);
  // Calm palette: folders take hues around the accent family, files stay neutral.
  const hues = [212, 262, 172, 32, 338, 140, 196, 288, 12, 52];
  const color = (r: Rect) => (r.n.isDir ? `hsl(${hues[r.i % hues.length]} 62% 58%)` : `hsl(220 8% 60%)`);

  function open(n: UsageNode) {
    if (n.isDir && n.children.length) path = [...path, n];
  }
  function reveal(n: UsageNode) {
    if (!n.path) return;
    if (n.isDir) pane.navigate(n.path);
    else pane.navigate(parent(n.path)!, "push", n.path);
  }
  function up() {
    if (path.length > 1) path = path.slice(0, -1);
    else if (parent(root)) pane.navigate(loc.usage(parent(root)!), "replace");
  }
</script>

<div class="usage">
  <div class="bar">
    <button class="btn ghost icon-btn" title={t("Up")} disabled={!tree || (path.length <= 1 && !parent(root))} onclick={up}><ArrowLeft size={16} /></button>
    <div class="crumbs">
      {#if path.length}
        {#each path as p, i}
          {#if i > 0}<span class="sep">/</span>{/if}
          <button class="crumb" class:last={i === path.length - 1} onclick={() => (path = path.slice(0, i + 1))}>{i === 0 ? root : p.name}</button>
        {/each}
      {:else}
        <span class="crumb last">{root}</span>
      {/if}
    </div>
    {#if node}
      <span class="total"><b>{size(node.size)}</b> · {t("{n} files", { n: node.files })}</span>
      <button class="btn" onclick={() => reveal(node!)}><FolderOpen size={14} /> {t("Open")}</button>
    {/if}
    <button class="btn ghost icon-btn" title={t("Scan again")} onclick={scan}><RotateCw size={15} /></button>
  </div>

  {#if !tree}
    <div class="scan">
      {#if failed}
        <b>{t("Couldn't analyze {name}", { name: root })}</b>
        <span class="muted">{task?.error ?? ""}</span>
        <button class="btn" onclick={scan}>{t("Try again")}</button>
      {:else}
        <svg class="ring" viewBox="0 0 48 48" aria-hidden="true"><circle cx="24" cy="24" r="20" /></svg>
        <div class="count">{(task?.progress?.done ?? 0).toLocaleString()} <span>{t("items")}</span></div>
        <div class="bytes">{t("{s} scanned", { s: size(task?.progress?.total ?? 0) })}</div>
        <div class="where" title={task?.progress?.message}>{task?.progress?.message ? baseName(task.progress.message) : t("Starting…")}</div>
        <button class="btn ghost" onclick={() => api.cancelTask(taskId)}><X size={14} /> {t("Stop")}</button>
      {/if}
    </div>
  {:else}
    <div class="body">
      <div class="map" bind:clientWidth={w} bind:clientHeight={h}>
        {#key node?.path}
          {#each rects as r (r.n.path + r.n.name)}
            <button
              class="block"
              class:dim={hover && hover !== r.n.path + r.n.name}
              class:small={r.w < 60 || r.h < 34}
              style:left="{r.x}px"
              style:top="{r.y}px"
              style:width="{r.w}px"
              style:height="{r.h}px"
              style:--c={color(r)}
              style:--d="{Math.min(r.i, 20) * 18}ms"
              title="{r.n.name} · {size(r.n.size)}"
              onmouseenter={() => (hover = r.n.path + r.n.name)}
              onmouseleave={() => (hover = null)}
              onclick={() => open(r.n)}
              ondblclick={() => reveal(r.n)}
            >
              {#if r.w > 78 && r.h > 40}
                <span class="bname">{r.n.name}</span>
                <span class="bsize">{size(r.n.size)}</span>
              {/if}
            </button>
          {/each}
        {/key}
      </div>

      <aside class="list">
        <div class="lhead">{t("Largest")}</div>
        {#each kids.slice(0, 40) as c, i (c.path + c.name)}
          {@const pct = node && node.size ? (c.size / node.size) * 100 : 0}
          <button
            class="row"
            class:hot={hover === c.path + c.name}
            onmouseenter={() => (hover = c.path + c.name)}
            onmouseleave={() => (hover = null)}
            onclick={() => (c.isDir && c.children.length ? open(c) : reveal(c))}
          >
            {#if c.path}<FileIcon item={{ path: c.path, kind: c.isDir ? "folder" : "other", isDir: c.isDir, offline: false }} size={18} />{:else}<span class="dot"></span>{/if}
            <span class="rname">{c.name}</span>
            <span class="rsize">{size(c.size)}</span>
            <i class="rbar" class:none={pct < 1} style:width="{pct}%" style:--c={c.isDir ? `hsl(${hues[i % hues.length]} 62% 58%)` : "hsl(220 8% 60%)"}></i>
          </button>
        {/each}
      </aside>
    </div>
  {/if}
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
    padding: 10px 14px;
    border-bottom: 1px solid var(--stroke);
  }
  .crumbs {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 2px;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
  }
  .sep {
    color: var(--text-3);
    padding: 0 2px;
  }
  .crumb {
    all: unset;
    padding: 3px 8px;
    border-radius: 6px;
    color: var(--text-2);
  }
  .crumb:hover {
    background: var(--glass-hover);
  }
  .crumb.last {
    color: var(--text);
    font-weight: 600;
  }
  .total {
    color: var(--text-2);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .scan {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 24px;
    text-align: center;
  }
  .ring {
    width: 56px;
    height: 56px;
    margin-bottom: 10px;
    animation: spin 1.1s linear infinite;
  }
  .ring circle {
    fill: none;
    stroke: var(--accent);
    stroke-width: 4;
    stroke-linecap: round;
    stroke-dasharray: 80 200;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .count {
    font: 600 28px var(--font-display);
    font-variant-numeric: tabular-nums;
  }
  .count span {
    font-size: 15px;
    font-weight: 400;
    color: var(--text-3);
  }
  .bytes {
    color: var(--text-2);
    font-variant-numeric: tabular-nums;
  }
  .where {
    max-width: 420px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
    color: var(--text-3);
    margin-bottom: 8px;
  }

  .body {
    flex: 1;
    display: flex;
    min-height: 0;
  }
  .map {
    position: relative;
    flex: 1;
    margin: 12px;
    min-width: 0;
  }
  .block {
    all: unset;
    position: absolute;
    box-sizing: border-box;
    border: 2px solid var(--surface);
    border-radius: 10px;
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    gap: 1px;
    overflow: hidden;
    color: #fff;
    background: var(--c);
    background-clip: padding-box;
    animation: grow var(--t-slow) var(--ease-out) both;
    animation-delay: var(--d);
    transition: opacity var(--t-fast), filter var(--t-fast);
  }
  @keyframes grow {
    from {
      opacity: 0;
      transform: scale(0.96);
    }
  }
  .block.small {
    padding: 0;
    border-width: 1.5px;
    border-radius: 5px;
  }
  .block:hover {
    filter: brightness(1.08);
  }
  .block.dim {
    opacity: 0.55;
  }
  .bname {
    font-weight: 600;
    font-size: 12.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-shadow: 0 1px 2px rgb(0 0 0 / 0.25);
  }
  .bsize {
    font-size: 11.5px;
    opacity: 0.9;
    font-variant-numeric: tabular-nums;
  }

  .list {
    width: 320px;
    flex: none;
    border-left: 1px solid var(--stroke);
    overflow-y: auto;
    padding: 10px 8px;
  }
  .lhead {
    font: 600 11.5px var(--font-ui);
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--text-3);
    padding: 2px 8px 8px;
  }
  .row {
    all: unset;
    position: relative;
    display: grid;
    grid-template-columns: 18px 1fr auto;
    align-items: center;
    gap: 10px;
    padding: 7px 8px 11px;
    border-radius: 8px;
    width: calc(100% - 16px);
  }
  .row:hover,
  .row.hot {
    background: var(--glass-hover);
  }
  .rname {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .rsize {
    font-variant-numeric: tabular-nums;
    color: var(--text-2);
    font-size: 12px;
  }
  .rbar {
    position: absolute;
    left: 36px;
    bottom: 4px;
    height: 3px;
    max-width: calc(100% - 44px);
    border-radius: 3px;
    background: var(--c);
  }
  .rbar.none {
    display: none;
  }
  .dot {
    width: 10px;
    height: 10px;
    margin-left: 4px;
    border-radius: 50%;
    background: var(--text-3);
  }
</style>
