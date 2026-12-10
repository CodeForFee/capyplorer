<!-- Start page. One 6-column grid for everything so folders, drives and recents line up. -->
<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { Clock } from "@lucide/svelte";
  import { size } from "../../lib/format";
  import { api } from "../../lib/ipc/api";
  import { baseName, parent } from "../../lib/paths";
  import type { Pane } from "../../lib/state/tabs.svelte";
  import { openMenu, ui } from "../../lib/state/ui.svelte";
  import { placeMenu } from "../../lib/actions.svelte";
  import FileIcon from "../FileIcon.svelte";

  let { pane }: { pane: Pane } = $props();
  let recent = $state<string[]>([]);
  $effect(() => {
    void pane.location;
    api.recent().then((r) => (recent = r.filter((p) => !p.startsWith("cp://") && parent(p) !== null).slice(0, 8)));
  });

  const labels: Record<string, string> = { desktop: "Desktop", downloads: "Downloads", documents: "Documents", pictures: "Pictures", music: "Music", videos: "Videos" };
  function place(e: MouseEvent, path: string) {
    e.preventDefault();
    e.stopPropagation();
    openMenu(e, placeMenu(path));
  }
  const folder = (path: string) => ({ path, kind: "folder" as const, isDir: true, offline: false });
</script>

<div class="home" style="view-transition-name: pane-content">
  <div class="wrap">
    <h2>{t("Folders")}</h2>
    <div class="grid">
      {#each ui.known.filter((k) => k.id !== "home") as k, i (k.id)}
        <button class="card tile" style:--d="{i * 25}ms" onclick={() => pane.navigate(k.path)} oncontextmenu={(e) => place(e, k.path)} data-drop={k.path}>
          <FileIcon item={folder(k.path)} size={40} />
          <span>{t(labels[k.id])}</span>
        </button>
      {/each}
    </div>

    <h2>{t("Drives")}</h2>
    <div class="grid">
      {#each ui.drives as d, i (d.path)}
        {@const used = d.total ? (d.total - d.free) / d.total : 0}
        <button class="card drive" style:--d="{150 + i * 25}ms" onclick={() => pane.navigate(d.path)} oncontextmenu={(e) => place(e, d.path)} data-drop={d.path}>
          <FileIcon item={folder(d.path)} size={36} />
          <div class="dinfo">
            <div class="dname"><b>{d.label || "Local Disk"}</b><span class="letter">{d.path.slice(0, 2)}</span></div>
            {#if d.total}
              <div class="bar" class:full={used > 0.9}><i style:width="{used * 100}%"></i></div>
              <div class="free">{t("{free} free of {total}", { free: size(d.free), total: size(d.total) })}</div>
            {/if}
          </div>
        </button>
      {/each}
    </div>

    {#if recent.length}
      <h2><Clock size={13} /> {t("Recent")}</h2>
      <div class="card recent" style:--d="260ms">
        {#each recent as p (p)}
          <button class="rrow" onclick={() => pane.navigate(p)} oncontextmenu={(e) => place(e, p)}>
            <FileIcon item={folder(p)} size={20} />
            <span class="rname ellipsis">{baseName(p)}</span>
            <span class="rpath ellipsis">{parent(p)}</span>
          </button>
        {/each}
      </div>
    {/if}
  </div>
</div>

<style>
  .home {
    height: 100%;
    overflow: auto;
    container-type: inline-size;
  }
  .wrap {
    max-width: 1080px;
    margin: 0 auto;
    padding: 18px 24px 28px;
  }
  h2 {
    display: flex;
    align-items: center;
    gap: 6px;
    font: 600 11.5px var(--font-ui);
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--text-3);
    margin: 18px 0 10px;
  }
  h2:first-child {
    margin-top: 4px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(6, minmax(0, 1fr));
    gap: 10px;
  }
  @container (max-width: 760px) {
    .grid {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
    .drive {
      grid-column: span 3 !important;
    }
  }
  .card {
    all: unset;
    box-sizing: border-box;
    border-radius: var(--r-l);
    background: var(--surface-2);
  }
  .tile,
  .drive {
    position: relative;
    display: flex;
    align-items: center;
    transition: transform var(--t-mid) var(--ease-spring), background var(--t-fast);
  }
  .tile:hover,
  .drive:hover {
    transform: translateY(-2px);
    background: var(--surface-3);
  }
  .tile:active,
  .drive:active {
    transform: scale(0.97);
  }
  .tile {
    flex-direction: column;
    justify-content: center;
    gap: 8px;
    height: 104px;
  }
  .drive {
    grid-column: span 2;
    gap: 14px;
    padding: 14px 16px;
    height: 84px;
  }
  .dinfo {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .dname {
    display: flex;
    align-items: baseline;
    gap: 6px;
  }
  .letter {
    font-size: 12px;
    color: var(--text-3);
  }
  .bar {
    height: 6px;
    border-radius: 6px;
    background: var(--glass-press);
    overflow: hidden;
  }
  .bar i {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--accent);
    transform-origin: left;
    animation: grow var(--t-slow) var(--ease-out) both;
    animation-delay: 80ms;
  }
  .bar.full i {
    background: var(--danger);
  }
  @keyframes grow {
    from {
      transform: scaleX(0);
    }
  }
  .free {
    font-size: 12px;
    color: var(--text-3);
    font-variant-numeric: tabular-nums;
  }
  .recent {
    display: flex;
    flex-direction: column;
    padding: 6px;
  }
  .rrow {
    all: unset;
    display: grid;
    grid-template-columns: 20px minmax(120px, 240px) 1fr;
    align-items: center;
    gap: 12px;
    height: 36px;
    padding: 0 10px;
    border-radius: var(--r-s);
    transition: background var(--t-fast);
  }
  .rrow:hover {
    background: var(--glass-hover);
  }
  .rpath {
    color: var(--text-3);
    font-size: 12px;
  }
</style>
