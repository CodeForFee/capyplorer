<!-- Glass context menu with submenus and keyboard support. Instant: no shell extensions involved. -->
<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { ChevronRight } from "@lucide/svelte";
  import Self from "./Menu.svelte";
  import { pop } from "../lib/motion/motion";
  import { ui, type MenuItem } from "../lib/state/ui.svelte";

  let { items, x, y, sub = false, onclose }: { items: MenuItem[]; x: number; y: number; sub?: boolean; onclose: () => void } = $props();

  let el: HTMLDivElement | undefined = $state();
  let pos = $state({ x: 0, y: 0 });
  let open = $state(-1);
  let hover = $state(-1);
  let subPos = $state({ x: 0, y: 0 });

  // Keep inside the window, flipping like native menus do.
  $effect(() => {
    if (!el) return;
    const r = el.getBoundingClientRect();
    let nx = x;
    let ny = y;
    if (nx + r.width > innerWidth - 6) nx = sub ? x - r.width - (el.parentElement?.offsetWidth ?? 0) : innerWidth - r.width - 6;
    if (ny + r.height > innerHeight - 6) ny = Math.max(6, innerHeight - r.height - 6);
    pos = { x: Math.max(6, nx), y: ny };
  });

  function enter(i: number, e: MouseEvent) {
    hover = i;
    const it = items[i];
    if (it.submenu) {
      const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
      subPos = { x: r.right + 2, y: r.top - 5 };
      open = i;
    } else open = -1;
  }

  function run(it: MenuItem) {
    if (it.disabled || it.submenu) return;
    onclose();
    it.run?.();
  }

  function key(e: KeyboardEvent) {
    if (sub && open < 0 && e.key !== "ArrowLeft") return;
    const live = items.map((it, i) => (it.separator || it.disabled ? -1 : i)).filter((i) => i >= 0);
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const k = live.indexOf(hover);
      hover = live[(k + (e.key === "ArrowDown" ? 1 : -1) + live.length) % live.length];
    } else if (e.key === "Enter" && hover >= 0) {
      e.preventDefault();
      run(items[hover]);
    } else if (e.key === "Escape") onclose();
  }
</script>

<svelte:window onkeydown={sub ? undefined : key} />

<div
  bind:this={el}
  class="menu glass-float"
  style:left="{pos.x}px"
  style:top="{pos.y}px"
  transition:pop={{ duration: sub ? 180 : 240 }}
  role="menu"
  tabindex="-1"
  oncontextmenu={(e) => e.preventDefault()}
>
  {#each items as it, i}
    {#if it.separator}
      <div class="sep"></div>
    {:else}
      <button class="mi" class:danger={it.danger} class:hot={hover === i} disabled={it.disabled} onmouseenter={(e) => enter(i, e)} onclick={() => run(it)} role="menuitem">
        <span class="ic">
          {#if it.img}<img src={it.img} alt="" width="16" height="16" />{:else if it.icon}<it.icon size={15} />{/if}
        </span>
        <span class="lbl">{t(it.label ?? "")}</span>
        {#if it.keys}<span class="keys">{it.keys}</span>{/if}
        {#if it.submenu}<ChevronRight size={14} class="faint" />{/if}
      </button>
      {#if it.submenu && open === i}
        <Self items={it.submenu} x={subPos.x} y={subPos.y} sub {onclose} />
      {/if}
    {/if}
  {/each}
</div>

<style>
  .menu {
    position: fixed;
    z-index: 1000;
    min-width: 230px;
    max-width: 340px;
    padding: 5px;
    border-radius: 12px;
    display: flex;
    flex-direction: column;
    outline: none;
  }
  .mi {
    all: unset;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 30px;
    padding: 0 10px 0 8px;
    border-radius: 7px;
    color: var(--text);
  }
  .mi.hot {
    background: var(--sel);
  }
  .mi:disabled {
    opacity: 0.4;
  }
  .mi.danger {
    color: var(--danger);
  }
  .ic {
    width: 18px;
    display: grid;
    place-items: center;
    color: var(--text-2);
  }
  .lbl {
    flex: 1;
    white-space: nowrap;
  }
  .keys {
    font-size: 11px;
    color: var(--text-3);
  }
  .sep {
    height: 1px;
    margin: 4px 8px;
    background: var(--stroke);
  }
</style>
