<!-- Renders stacked dialogs plus the promise-based confirm/prompt. -->
<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { fade, rise } from "../lib/motion/motion";
  import { closeDialog, setConfirm, setPrompt, ui } from "../lib/state/ui.svelte";

  let ask = $state<null | { title: string; body?: string; ok?: string; danger?: boolean; resolve: (v: boolean) => void }>(null);
  let input = $state<null | { title: string; value: string; ok?: string; selectStem?: boolean; resolve: (v: string | null) => void }>(null);

  setConfirm((o) => new Promise((resolve) => (ask = { ...o, resolve })));
  setPrompt((o) => new Promise((resolve) => (input = { value: "", ...o, resolve })));

  function answer(v: boolean) {
    ask?.resolve(v);
    ask = null;
  }
  function submit(v: string | null) {
    input?.resolve(v);
    input = null;
  }
  function focusSel(node: HTMLInputElement, stem?: boolean) {
    node.focus();
    const dot = node.value.lastIndexOf(".");
    if (stem && dot > 0) node.setSelectionRange(0, dot);
    else node.select();
  }
  function autofocus(node: HTMLElement) {
    node.focus();
  }
</script>

{#each ui.dialogs as d (d.id)}
  <div class="scrim" transition:fade onpointerdown={() => closeDialog(d.id)} role="presentation"></div>
  <div class="dialog glass-float" transition:rise role="dialog" onkeydown={(e) => { e.stopPropagation(); if (e.key === "Escape") closeDialog(d.id); }} tabindex="-1">
    <d.component {...d.props} close={() => closeDialog(d.id)} />
  </div>
{/each}

{#if ask}
  <div class="scrim top" transition:fade role="presentation"></div>
  <div class="dialog small top" transition:rise role="alertdialog" tabindex="-1" onkeydown={(e) => { e.stopPropagation(); if (e.key === "Escape") answer(false); if (e.key === "Enter") answer(true); }}>
    <h3>{ask.title}</h3>
    {#if ask.body}<p class="muted">{ask.body}</p>{/if}
    <div class="btns">
      <button class="btn" onclick={() => answer(false)}>{t("Cancel")}</button>
      <button class="btn {ask.danger ? 'danger' : 'primary'}" use:autofocus onclick={() => answer(true)}>{ask.ok ?? t("OK")}</button>
    </div>
  </div>
{/if}

{#if input}
  <div class="scrim top" transition:fade role="presentation"></div>
  <div class="dialog small top" transition:rise role="dialog" tabindex="-1">
    <h3>{input.title}</h3>
    <input class="field wide" bind:value={input.value} use:focusSel={input.selectStem} onkeydown={(e) => { e.stopPropagation(); if (e.key === "Enter") submit(input!.value.trim() || null); if (e.key === "Escape") submit(null); }} />
    <div class="btns">
      <button class="btn" onclick={() => submit(null)}>{t("Cancel")}</button>
      <button class="btn primary" onclick={() => submit(input!.value.trim() || null)}>{input.ok ?? t("OK")}</button>
    </div>
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 650;
    background: var(--scrim);
  }
  .dialog {
    position: fixed;
    z-index: 651;
    inset: 0;
    margin: auto;
    height: fit-content;
    width: min(680px, 92vw);
    max-height: 86vh;
    overflow: auto;
    padding: 20px 22px;
    border-radius: 20px;
    outline: none;
  }
  .scrim.top {
    z-index: 850;
  }
  .dialog.top {
    z-index: 851;
  }
  .dialog.small {
    width: min(440px, 92vw);
  }
  h3 {
    margin: 0 0 8px;
    font: 600 16px var(--font-display);
  }
  .wide {
    width: 100%;
    margin: 8px 0 4px;
  }
  .btns {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 16px;
  }
</style>
