<!-- Transfers and background tasks: progress, speed, ETA, pause/cancel; plus conflict prompts. -->
<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { ArrowRight, Pause, Play, X } from "@lucide/svelte";
  import { eta, size, speed, date } from "../lib/format";
  import { api } from "../lib/ipc/api";
  import type { Resolution } from "../lib/ipc/types";
  import { rise, slideRight } from "../lib/motion/motion";
  import { baseName } from "../lib/paths";
  import { isFinal, jobs } from "../lib/state/jobs.svelte";
  import { ui } from "../lib/state/ui.svelte";
  import { flip } from "svelte/animate";

  const verbs = { copy: "Copying", move: "Moving", delete: "Deleting", deletePermanent: "Deleting" };
  let applyAll = $state(false);
  const conflict = $derived(jobs.conflicts[0]);

  function resolve(r: Resolution) {
    const c = conflict;
    if (!c) return;
    void api.resolve(c.jobId, r, applyAll);
    jobs.conflicts = jobs.conflicts.slice(1).filter((x) => !(applyAll && x.jobId === c.jobId));
    applyAll = false;
  }
</script>

{#if ui.opsOpen && (jobs.list.length || jobs.tasks.some((t) => !t.quiet))}
  <div class="ops glass-float" transition:slideRight>
    <div class="head">
      <b>{t("Activity")}</b>
      <button class="btn ghost icon-btn" aria-label={t("Hide")} onclick={() => (ui.opsOpen = false)}><X size={14} /></button>
    </div>
    {#each jobs.list as j (j.id)}
      {@const pct = j.bytesTotal ? j.bytesDone / j.bytesTotal : j.filesTotal ? j.filesDone / j.filesTotal : 0}
      <div class="job" animate:flip={{ duration: 220 }}>
        <div class="line">
          <span class="ellipsis">
            {#if j.state === "done"}{t("Done")}{:else if j.state === "failed"}{t("Finished with errors")}{:else if j.state === "cancelled"}{t("Cancelled")}{:else if j.state === "paused"}{t("Paused")}{:else if j.state === "queued"}{t("Waiting")}{:else}{t(verbs[j.kind])}{/if}
            {t(j.filesTotal === 1 ? "{n} item" : "{n} items", { n: j.filesTotal })}
            {#if j.dest}<ArrowRight size={11} /> {baseName(j.dest)}{/if}
          </span>
          {#if !isFinal(j.state)}
            {#if j.kind === "copy" || j.kind === "move"}
              <button class="btn ghost icon-btn" aria-label={t("Pause")} onclick={() => api.pause(j.id, j.state !== "paused")}>
                {#if j.state === "paused"}<Play size={13} />{:else}<Pause size={13} />{/if}
              </button>
            {/if}
            <button class="btn ghost icon-btn" aria-label={t("Cancel")} onclick={() => api.cancelJob(j.id)}><X size={13} /></button>
          {/if}
        </div>
        <div class="progress" class:indeterminate={j.state === "running" && !j.bytesTotal && !j.filesDone}><i style:width="{pct * 100}%"></i></div>
        <div class="sub faint">
          {#if j.bytesTotal}<span class="mono">{size(j.bytesDone)} / {size(j.bytesTotal)}</span>{/if}
          {#if j.state === "running" && j.speed}<span class="mono">{speed(j.speed)}</span><span>{eta(j.bytesTotal - j.bytesDone, j.speed)}</span>{/if}
          {#if j.current}<span class="ellipsis cur">{baseName(j.current)}</span>{/if}
        </div>
        {#if j.errors.length}<div class="err ellipsis" title={j.errors.join("\n")}>{j.errors[0]}</div>{/if}
      </div>
    {/each}
    {#each jobs.tasks.filter((tk) => !tk.quiet) as tk (tk.id)}
      {@const p = tk.progress}
      <div class="job" animate:flip={{ duration: 220 }}>
        <div class="line">
          <span class="ellipsis">{tk.state === "done" ? `${t("Done")}: ` : tk.state === "failed" ? `${t("Failed")}: ` : ""}{tk.label}</span>
          {#if tk.state === "running"}<button class="btn ghost icon-btn" aria-label={t("Cancel")} onclick={() => api.cancelTask(tk.id)}><X size={13} /></button>{/if}
        </div>
        <div class="progress" class:indeterminate={tk.state === "running" && !p?.total}><i style:width="{p?.total ? (p.done / p.total) * 100 : tk.state === 'done' ? 100 : 0}%"></i></div>
        {#if p?.message}<div class="sub faint ellipsis">{p.message}</div>{/if}
      </div>
    {/each}
  </div>
{/if}

{#if conflict}
  <div class="scrim" role="presentation"></div>
  <div class="conflict glass-float" transition:rise role="alertdialog" aria-label={t("File conflict")}>
    <h3>{t("“{name}” already exists", { name: baseName(conflict.dst) })}</h3>
    <div class="cmp">
      <div><span class="faint">{t("Incoming")}</span><b class="mono">{size(conflict.srcSize)}</b><span class="muted">{date(conflict.srcModified)}</span>{#if conflict.srcModified > conflict.dstModified}<i class="newer">{t("newer")}</i>{/if}</div>
      <div><span class="faint">{t("Existing")}</span><b class="mono">{size(conflict.dstSize)}</b><span class="muted">{date(conflict.dstModified)}</span>{#if conflict.dstModified > conflict.srcModified}<i class="newer">{t("newer")}</i>{/if}</div>
    </div>
    <label class="all"><input type="checkbox" bind:checked={applyAll} /> {t("Do this for all conflicts in this transfer")}</label>
    <div class="btns">
      <button class="btn" onclick={() => resolve("cancel")}>{t("Cancel transfer")}</button>
      <span class="grow"></span>
      <button class="btn" onclick={() => resolve("skip")}>{t("Skip")}</button>
      <button class="btn" onclick={() => resolve("keepBoth")}>{t("Keep both")}</button>
      <button class="btn primary" onclick={() => resolve("replace")}>{t("Replace")}</button>
    </div>
  </div>
{/if}

<style>
  .ops {
    position: fixed;
    right: 18px;
    bottom: 46px;
    z-index: 500;
    width: 360px;
    max-height: 50vh;
    overflow-y: auto;
    padding: 8px 10px 10px;
    border-radius: 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-left: 4px;
  }
  .job {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 2px 4px;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 4px;
    min-height: 26px;
  }
  .line > span {
    flex: 1;
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .sub {
    display: flex;
    gap: 10px;
    font-size: 11px;
  }
  .cur {
    flex: 1;
    min-width: 0;
  }
  .err {
    font-size: 11px;
    color: var(--danger);
  }
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 800;
    background: var(--scrim);
  }
  .conflict {
    position: fixed;
    z-index: 801;
    top: 50%;
    left: 50%;
    width: 480px;
    margin: -150px 0 0 -240px;
    padding: 20px;
    border-radius: 18px;
  }
  h3 {
    margin: 0 0 14px;
    font: 600 16px var(--font-display);
    word-break: break-word;
  }
  .cmp {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }
  .cmp > div {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 10px 12px;
    border-radius: 12px;
    background: var(--glass-1);
    border: 1px solid var(--stroke);
  }
  .newer {
    font-style: normal;
    font-size: 11px;
    color: var(--accent);
  }
  .all {
    display: flex;
    gap: 8px;
    align-items: center;
    margin: 14px 0;
    color: var(--text-2);
  }
  .btns {
    display: flex;
    gap: 8px;
  }
  .grow {
    flex: 1;
  }
</style>
