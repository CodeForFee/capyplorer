<!-- Recycle Bin: restore or permanently delete. -->
<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { RotateCcw, Trash2 } from "@lucide/svelte";
  import { date } from "../../lib/format";
  import { api } from "../../lib/ipc/api";
  import type { TrashItem } from "../../lib/ipc/types";
  import { parent } from "../../lib/paths";
  import { confirm, errorToast, toast } from "../../lib/state/ui.svelte";
  import FileIcon from "../FileIcon.svelte";

  let items = $state<TrashItem[]>([]);
  let selected = $state<Set<string>>(new Set());
  let loading = $state(true);

  async function load() {
    loading = true;
    items = (await api.trashList().catch((e) => (errorToast(e), []))).sort((a, b) => b.deleted - a.deleted);
    selected = new Set([...selected].filter((id) => items.some((i) => i.id === id)));
    loading = false;
  }
  $effect(() => void load());

  const targets = () => (selected.size ? [...selected] : []);

  async function restore() {
    const ids = targets();
    if (!ids.length) return;
    await api.trashRestore(ids).then(() => toast(t("Restored {n} item(s)", { n: ids.length }), { kind: "ok" })).catch(errorToast);
    selected = new Set();
    void load();
  }

  async function purge(all = false) {
    const ids = all ? items.map((i) => i.id) : targets();
    if (!ids.length) return;
    const ok = await confirm({ title: all ? t("Empty the Recycle Bin?") : t("Permanently delete {n} item(s)?", { n: ids.length }), body: t("This cannot be undone."), ok: t("Delete permanently"), danger: true });
    if (!ok) return;
    await api.trashPurge(ids).catch(errorToast);
    selected = new Set();
    void load();
  }

  function click(e: MouseEvent, id: string) {
    const s = new Set(e.ctrlKey ? selected : []);
    if (s.has(id)) s.delete(id);
    else s.add(id);
    selected = s;
  }
</script>

<div class="trash" style="view-transition-name: pane-content">
  <div class="bar">
    <button class="btn" disabled={!selected.size} onclick={restore}><RotateCcw size={14} /> {t("Restore")}</button>
    <button class="btn" disabled={!selected.size} onclick={() => purge()}><Trash2 size={14} /> {t("Delete permanently")}</button>
    <span class="spacer"></span>
    <button class="btn danger" disabled={!items.length} onclick={() => purge(true)}>{t("Empty Recycle Bin")}</button>
  </div>
  {#if !loading && !items.length}
    <div class="empty faint">{t("The Recycle Bin is empty")}</div>
  {/if}
  <div class="rows">
    {#each items as it (it.id)}
      <div class="row" class:selected={selected.has(it.id)} onclick={(e) => click(e, it.id)} ondblclick={() => { selected = new Set([it.id]); restore(); }} role="option" aria-selected={selected.has(it.id)} tabindex="-1" onkeydown={() => {}}>
        <FileIcon item={{ path: it.original, kind: "other", isDir: false, offline: true }} size={18} />
        <span class="ellipsis">{it.name}</span>
        <span class="faint ellipsis">{parent(it.original)}</span>
        <span class="muted">{date(it.deleted)}</span>
      </div>
    {/each}
  </div>
</div>

<style>
  .trash {
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  .bar {
    display: flex;
    gap: 8px;
    padding: 10px 12px;
    border-bottom: 1px solid var(--stroke);
  }
  .spacer {
    flex: 1;
  }
  .rows {
    flex: 1;
    overflow: auto;
    padding: 4px;
  }
  .row {
    display: grid;
    grid-template-columns: 22px minmax(160px, 1.2fr) 1fr 150px;
    gap: 10px;
    align-items: center;
    height: 30px;
    padding: 0 10px;
    border-radius: var(--r-s);
  }
  .row:hover {
    background: var(--glass-hover);
  }
  .row.selected {
    background: var(--sel);
  }
  .empty {
    padding: 40px;
    text-align: center;
  }
</style>
