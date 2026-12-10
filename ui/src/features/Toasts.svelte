<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { CircleAlert, CircleCheck, Info, X } from "@lucide/svelte";
  import { flip } from "svelte/animate";
  import { rise } from "../lib/motion/motion";
  import { dismiss, ui } from "../lib/state/ui.svelte";
</script>

<div class="toasts" aria-live="polite">
  {#each ui.toasts as toast (toast.id)}
    <div class="toast glass-float" class:error={toast.kind === "error"} animate:flip={{ duration: 260 }} transition:rise={{ y: 18 }}>
      {#if toast.kind === "error"}<CircleAlert size={16} />{:else if toast.kind === "ok"}<CircleCheck size={16} />{:else}<Info size={16} />{/if}
      <span class="txt">{toast.text}</span>
      {#if toast.action}
        <button class="btn ghost act" onclick={() => { toast.action?.run(); dismiss(toast.id); }}>{toast.action.label}</button>
      {/if}
      <button class="btn ghost icon-btn x" aria-label={t("Dismiss")} onclick={() => dismiss(toast.id)}><X size={13} /></button>
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    left: 50%;
    bottom: 22px;
    transform: translateX(-50%);
    z-index: 900;
    display: flex;
    flex-direction: column;
    gap: 8px;
    align-items: center;
    pointer-events: none;
  }
  .toast {
    pointer-events: auto;
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 280px;
    max-width: 620px;
    padding: 6px 6px 6px 14px;
    border-radius: 999px;
    color: var(--text);
  }
  .toast :global(svg:first-child) {
    color: var(--accent);
    flex: none;
  }
  .toast.error :global(svg:first-child) {
    color: var(--danger);
  }
  .txt {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .act {
    color: var(--accent);
    font-weight: 600;
    border-radius: 999px;
  }
  .x {
    border-radius: 999px;
  }
</style>
