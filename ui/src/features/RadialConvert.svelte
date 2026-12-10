<!--
  Radial convert menu. Hold the mouse on a file: a ring fills around the cursor,
  then a pie of formats opens right there. Keep holding, slide toward a slice,
  release to convert. Release in the middle (or Esc) to cancel.
-->
<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { X } from "@lucide/svelte";
  import { quickConvert } from "../lib/actions.svelte";
  import { reducedMotion } from "../lib/motion/motion";
  import { ui } from "../lib/state/ui.svelte";

  const R = 118; // outer radius
  const r = 40; // inner (cancel) radius
  const GAP = 2.2; // degrees between slices

  let px = $state(0);
  let py = $state(0);
  const menu = $derived(ui.radial);

  // Keep the whole pie inside the window.
  const cx = $derived(menu ? Math.min(Math.max(menu.x, R + 12), innerWidth - R - 12) : 0);
  const cy = $derived(menu ? Math.min(Math.max(menu.y, R + 12), innerHeight - R - 12) : 0);
  const n = $derived(menu?.targets.length ?? 0);
  const step = $derived(n ? 360 / n : 0);

  /** Slice under the pointer, or -1 in the middle. */
  const hot = $derived.by(() => {
    if (!menu || !n) return -1;
    const dx = px - cx;
    const dy = py - cy;
    if (Math.hypot(dx, dy) < r) return -1;
    // 0° = straight up, clockwise; slice 0 is centered on top.
    const deg = ((Math.atan2(dy, dx) * 180) / Math.PI + 90 + step / 2 + 360) % 360;
    return Math.floor(deg / step) % n;
  });

  function polar(deg: number, rad: number) {
    const a = ((deg - 90) * Math.PI) / 180;
    return [rad * Math.cos(a), rad * Math.sin(a)];
  }

  function slice(i: number) {
    const a0 = i * step - step / 2 + GAP / 2;
    const a1 = i * step + step / 2 - GAP / 2;
    const [x0, y0] = polar(a0, R);
    const [x1, y1] = polar(a1, R);
    const [x2, y2] = polar(a1, r + 4);
    const [x3, y3] = polar(a0, r + 4);
    const large = a1 - a0 > 180 ? 1 : 0;
    return `M${x0},${y0} A${R},${R} 0 ${large} 1 ${x1},${y1} L${x2},${y2} A${r + 4},${r + 4} 0 ${large} 0 ${x3},${y3} Z`;
  }

  function close() {
    ui.radial = null;
  }

  $effect(() => {
    if (!menu) return;
    px = menu.x;
    py = menu.y;
    const move = (e: PointerEvent) => {
      px = e.clientX;
      py = e.clientY;
    };
    const up = () => {
      // Read the choice before closing: `menu` and `hot` are derived from ui.radial.
      const m = ui.radial;
      const t = m && hot >= 0 ? m.targets[hot] : null;
      close();
      if (m && t) void quickConvert(m.paths, t.id);
    };
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        close();
      }
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("keydown", key, true);
    return () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("keydown", key, true);
    };
  });

  const still = reducedMotion();
</script>

{#if ui.hold}
  <!-- Hold feedback: a ring that fills before the pie opens. -->
  <svg class="hold" style:left="{ui.hold.x}px" style:top="{ui.hold.y}px" width="44" height="44" viewBox="-22 -22 44 44" aria-hidden="true">
    <circle r="17" class="track" />
    <circle r="17" class="fill" pathLength="100" />
  </svg>
{/if}

{#if menu}
  <div class="veil" role="presentation"></div>
  <div class="radial" class:still style:left="{cx}px" style:top="{cy}px" role="menu" aria-label={t("Convert to")}>
    <svg width={R * 2 + 24} height={R * 2 + 24} viewBox="{-R - 12} {-R - 12} {R * 2 + 24} {R * 2 + 24}">
      {#each menu.targets as t, i (t.id)}
        {@const [lx, ly] = polar(i * step, (R + r) / 2 + 2)}
        {@const [ox, oy] = polar(i * step, 7)}
        <g class="seg" class:hot={hot === i} style:--i={i} style:--ox="{ox}px" style:--oy="{oy}px">
          <path d={slice(i)} />
          <text x={lx} y={ly + 1}>{t.label}</text>
        </g>
      {/each}
      <circle class="center" class:hot={hot < 0} r={r - 2} />
    </svg>
    <div class="mid" class:hot={hot < 0}>
      {#if hot >= 0}
        <b>{menu.targets[hot].label}</b>
        <small>{t(menu.paths.length === 1 ? "{n} file" : "{n} files", { n: menu.paths.length })}</small>
      {:else}
        <X size={16} />
        <small>{t("Cancel")}</small>
      {/if}
    </div>
  </div>
{/if}

<style>
  .hold {
    position: fixed;
    z-index: 1200;
    translate: -50% -50%;
    pointer-events: none;
  }
  .hold circle {
    fill: none;
    stroke-width: 4;
  }
  .hold .track {
    stroke: rgb(var(--accent-rgb) / 0.2);
  }
  .hold .fill {
    stroke: var(--accent);
    stroke-linecap: round;
    stroke-dasharray: 100;
    stroke-dashoffset: 100;
    transform: rotate(-90deg);
    animation: fill 340ms linear forwards;
  }
  @keyframes fill {
    to {
      stroke-dashoffset: 0;
    }
  }
  .veil {
    position: fixed;
    inset: 0;
    z-index: 1190;
    background: rgb(0 0 0 / 0.08);
    animation: veil var(--t-mid) ease-out both;
  }
  @keyframes veil {
    from {
      opacity: 0;
    }
  }
  .radial {
    position: fixed;
    z-index: 1200;
    translate: -50% -50%;
    pointer-events: none;
    filter: drop-shadow(0 18px 40px rgb(0 0 0 / 0.28));
    animation: open 420ms var(--ease-spring) both;
  }
  @keyframes open {
    from {
      opacity: 0;
      scale: 0.55;
      rotate: -18deg;
    }
  }
  .seg {
    animation: seg-in 380ms var(--ease-spring) both;
    animation-delay: calc(var(--i) * 22ms);
    transform-origin: 0 0;
  }
  @keyframes seg-in {
    from {
      opacity: 0;
      scale: 0.7;
    }
  }
  .seg path {
    fill: var(--surface);
    stroke: var(--stroke-strong);
    stroke-width: 1;
    transition: fill var(--t-fast), translate var(--t-mid) var(--ease-spring);
  }
  .seg text {
    fill: var(--text);
    font: 600 12.5px var(--font-ui);
    text-anchor: middle;
    dominant-baseline: middle;
    transition: fill var(--t-fast), translate var(--t-mid) var(--ease-spring);
  }
  .seg.hot path,
  .seg.hot text {
    translate: var(--ox) var(--oy);
  }
  .seg.hot path {
    fill: var(--accent);
    stroke: transparent;
  }
  .seg.hot text {
    fill: var(--on-accent);
  }
  .center {
    fill: var(--surface-2);
    stroke: var(--stroke-strong);
    transition: fill var(--t-fast);
  }
  .center.hot {
    fill: var(--surface-3);
  }
  .mid {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 1px;
    color: var(--text);
  }
  .mid b {
    font: 700 14px var(--font-display);
    color: var(--accent);
  }
  .mid small {
    font-size: 10.5px;
    color: var(--text-3);
  }
  .still,
  .still .seg {
    animation: none;
  }
</style>
