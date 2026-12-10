<!-- Batch rename with a live preview. One undo step for the whole batch. -->
<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { ArrowRight } from "@lucide/svelte";
  import { api } from "../../lib/ipc/api";
  import type { Item, RenameRule } from "../../lib/ipc/types";
  import { activePane } from "../../lib/state/tabs.svelte";
  import { errorToast, toast } from "../../lib/state/ui.svelte";

  let { items, dir, close }: { items: Item[]; dir: string; close: () => void } = $props();

  const rule = $state<RenameRule>({ find: "", replace: "", regex: false, caseSensitive: false, template: "", case: "keep", start: 1, step: 1, includeExt: false });
  let preview = $state<({ Ok: string } | { Err: string })[]>([]);

  $effect(() => {
    const r = $state.snapshot(rule);
    const names = items.map((i) => i.name);
    const t = setTimeout(() => api.renamePreview(names, r).then((p) => (preview = p)), 60);
    return () => clearTimeout(t);
  });

  const rows = $derived(items.map((it, i) => ({ from: it.name, to: preview[i] && "Ok" in preview[i] ? (preview[i] as { Ok: string }).Ok : null, err: preview[i] && "Err" in preview[i] ? (preview[i] as { Err: string }).Err : null })));
  const changed = $derived(rows.filter((r) => r.to && r.to !== r.from));
  const dupes = $derived.by(() => {
    const seen = new Map<string, number>();
    for (const r of rows) if (r.to) seen.set(r.to.toLowerCase(), (seen.get(r.to.toLowerCase()) ?? 0) + 1);
    return new Set([...seen].filter(([, n]) => n > 1).map(([k]) => k));
  });
  const ok = $derived(changed.length > 0 && !rows.some((r) => r.err) && dupes.size === 0);

  async function apply() {
    try {
      await api.batchRename(dir, changed.map((r) => [r.from, r.to!] as [string, string]));
      toast(t("Renamed {n} items", { n: changed.length }), { kind: "ok" });
      close();
      void activePane().refresh();
    } catch (e) {
      errorToast(e);
    }
  }
</script>

<h3>{t("Rename {n} items", { n: items.length })}</h3>
<div class="form">
  <label>{t("Find")} <input class="field" bind:value={rule.find} placeholder={t("text or pattern")} /></label>
  <label>{t("Replace with")} <input class="field" bind:value={rule.replace} /></label>
  <label class="wide">{t("Name template")} <input class="field" bind:value={rule.template} placeholder={"{name}.{ext}   e.g.  Trip {n:3}.{ext}"} /></label>
  <label>Case
    <select class="field" bind:value={rule.case}>
      <option value="keep">{t("Keep")}</option><option value="lower">{t("lowercase")}</option><option value="upper">{t("UPPERCASE")}</option><option value="title">{t("Title Case")}</option>
    </select>
  </label>
  <label>{t("Number from")} <input class="field" type="number" bind:value={rule.start} /></label>
  <div class="checks wide">
    <label><input type="checkbox" bind:checked={rule.regex} /> {t("Regular expression")}</label>
    <label><input type="checkbox" bind:checked={rule.caseSensitive} /> {t("Match case")}</label>
    <label><input type="checkbox" bind:checked={rule.includeExt} /> {t("Include extension")}</label>
  </div>
</div>

<div class="table glass">
  {#each rows.slice(0, 400) as r}
    <div class="row" class:bad={r.err || (r.to && dupes.has(r.to.toLowerCase()))} class:same={r.to === r.from}>
      <span class="ellipsis">{r.from}</span>
      <ArrowRight size={12} class="faint" />
      <span class="ellipsis">{r.err ?? r.to ?? "…"}</span>
    </div>
  {/each}
</div>

<div class="btns">
  <span class="faint">{t("{n} will change", { n: changed.length })}{dupes.size ? ` · ${t("{n} name clash(es)", { n: dupes.size })}` : ""}</span>
  <span class="grow"></span>
  <button class="btn" onclick={close}>{t("Cancel")}</button>
  <button class="btn primary" disabled={!ok} onclick={apply}>{t("Rename")}</button>
</div>

<style>
  h3 {
    margin: 0 0 14px;
    font: 600 18px var(--font-display);
  }
  .form {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px 12px;
  }
  .form label {
    display: flex;
    flex-direction: column;
    gap: 5px;
    color: var(--text-2);
  }
  .wide {
    grid-column: 1 / -1;
  }
  .checks {
    display: flex;
    gap: 16px;
    flex-direction: row !important;
  }
  .checks label {
    flex-direction: row;
    align-items: center;
  }
  .table {
    margin-top: 14px;
    max-height: 260px;
    overflow: auto;
    padding: 6px;
    border-radius: 12px;
  }
  .row {
    display: grid;
    grid-template-columns: 1fr 16px 1fr;
    gap: 8px;
    align-items: center;
    padding: 4px 8px;
    border-radius: 6px;
  }
  .row.same {
    opacity: 0.5;
  }
  .row.bad {
    background: rgb(229 72 77 / 0.14);
  }
  .btns {
    display: flex;
    gap: 8px;
    margin-top: 16px;
    align-items: center;
  }
  .grow {
    flex: 1;
  }
</style>
