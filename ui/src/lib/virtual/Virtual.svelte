<!--
  Virtualized list/grid. Only the visible rows (+ a small overscan) exist in the
  DOM, so a folder with a million files costs the same as one with fifty.
  List mode: cellWidth = 0. Grid mode: cellWidth > 0, columns fill the width.
-->
<script lang="ts" generics="T">
  import type { Snippet } from "svelte";

  let {
    items,
    rowHeight,
    cellWidth = 0,
    gap = 0,
    padding = 0,
    row,
    scrollTop = $bindable(0),
    el = $bindable(),
    cols = $bindable(1),
    ...rest
  }: {
    items: T[];
    rowHeight: number;
    cellWidth?: number;
    gap?: number;
    padding?: number;
    row: Snippet<[T, number, { x: number; y: number; w: number }]>;
    scrollTop?: number;
    el?: HTMLDivElement;
    cols?: number;
    [k: string]: unknown;
  } = $props();

  let height = $state(0);
  let width = $state(0);

  $effect(() => {
    cols = cellWidth ? Math.max(1, Math.floor((width - padding * 2 + gap) / (cellWidth + gap))) : 1;
  });
  const rows = $derived(Math.ceil(items.length / cols));
  // The browser clamps scrolling silently (no scroll event) when the content
  // shrinks, e.g. switching grid → list. Clamp here too so rows never vanish.
  const top = $derived(Math.max(0, Math.min(scrollTop, rows * rowHeight + padding * 2 - height)));
  const first = $derived(Math.max(0, Math.floor((top - padding) / rowHeight) - 3));
  const last = $derived(Math.min(rows, Math.ceil((top + height) / rowHeight) + 3));
  // Re-read the real position after any layout change.
  $effect(() => {
    void rowHeight;
    void cols;
    void items.length;
    if (el)
      queueMicrotask(() => {
        if (el) scrollTop = el.scrollTop;
      });
  });
  // Grid cells share the leftover width so the grid looks justified.
  const cellW = $derived(cellWidth ? Math.floor((width - padding * 2 - gap * (cols - 1)) / cols) : width);

  const visible = $derived.by(() => {
    const out: { i: number; x: number; y: number }[] = [];
    for (let r = first; r < last; r++)
      for (let c = 0; c < cols; c++) {
        const i = r * cols + c;
        if (i >= items.length) break;
        out.push({ i, x: padding + c * (cellW + gap), y: padding + r * rowHeight });
      }
    return out;
  });

  /** Scroll the minimum needed to show item `i`. */
  export function ensureVisible(i: number) {
    if (!el || i < 0) return;
    const top = padding + Math.floor(i / cols) * rowHeight;
    if (top < el.scrollTop) el.scrollTop = top - padding;
    else if (top + rowHeight > el.scrollTop + height) el.scrollTop = top + rowHeight - height + padding;
  }

  /** Item indices inside a content-space rectangle (rubber-band selection). */
  export function indicesIn(x1: number, y1: number, x2: number, y2: number): number[] {
    const [ax, bx] = x1 < x2 ? [x1, x2] : [x2, x1];
    const [ay, by] = y1 < y2 ? [y1, y2] : [y2, y1];
    const r0 = Math.max(0, Math.floor((ay - padding) / rowHeight));
    const r1 = Math.min(rows - 1, Math.floor((by - padding) / rowHeight));
    const out: number[] = [];
    for (let r = r0; r <= r1; r++)
      for (let c = 0; c < cols; c++) {
        const x = padding + c * (cellW + gap);
        if (cellWidth && (x + cellW < ax || x > bx)) continue;
        const i = r * cols + c;
        if (i < items.length) out.push(i);
      }
    return out;
  }
</script>

<div
  class="vscroll"
  bind:this={el}
  bind:clientHeight={height}
  bind:clientWidth={width}
  onscroll={(e) => (scrollTop = e.currentTarget.scrollTop)}
  {...rest}
>
  <div class="spacer" style:height="{rows * rowHeight + padding * 2}px">
    {#each visible as v (v.i)}
      {@render row(items[v.i], v.i, { x: v.x, y: v.y, w: cellW })}
    {/each}
  </div>
</div>

<style>
  .vscroll {
    position: relative;
    overflow-y: auto;
    overflow-x: hidden;
    height: 100%;
    contain: strict;
  }
  .spacer {
    position: relative;
    width: 100%;
  }
</style>
