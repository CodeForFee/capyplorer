<!-- Real Windows icons/thumbnails from the shell (via the thumb:// protocol), lazy and cached. -->
<script lang="ts">
  import { thumbUrl } from "../lib/ipc/api";
  import type { Item } from "../lib/ipc/types";
  import { File } from "@lucide/svelte";

  let { item, size = 16, thumb = false }: { item: Pick<Item, "path" | "kind" | "offline" | "isDir">; size?: number; thumb?: boolean } = $props();

  const visual = $derived(["image", "video", "pdf", "document", "font"].includes(item.kind));
  // Never ask for a thumbnail of a cloud-only file: that would download it.
  const mode = $derived(thumb && visual && !item.offline ? "thumb" : "icon");
  const px = $derived(Math.round(size * (window.devicePixelRatio || 1)));
  let failed = $state(false);
</script>

{#if failed}
  <span class="fallback" style:width="{size}px" style:height="{size}px"><File size={Math.round(size * 0.8)} /></span>
{:else}
  <img
    src={thumbUrl(item.path, mode === "icon" ? Math.min(256, Math.max(32, px)) : px, mode)}
    alt=""
    width={size}
    height={size}
    loading="lazy"
    decoding="async"
    draggable="false"
    class:thumb={mode === "thumb"}
    onerror={() => (failed = true)}
  />
{/if}

<style>
  img {
    object-fit: contain;
    flex: none;
    display: block;
  }
  img.thumb {
    border-radius: 6px;
    filter: drop-shadow(0 2px 6px rgb(0 0 0 / 0.18));
  }
  .fallback {
    display: grid;
    place-items: center;
    color: var(--text-3);
    flex: none;
  }
</style>
