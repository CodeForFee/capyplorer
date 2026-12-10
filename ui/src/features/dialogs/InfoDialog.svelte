<!-- Details for the selection, with folder sizes and file checksums on demand. -->
<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { Copy } from "@lucide/svelte";
  import { dateFull, kindLabel, size } from "../../lib/format";
  import { api } from "../../lib/ipc/api";
  import type { Item } from "../../lib/ipc/types";
  import { runTask } from "../../lib/state/jobs.svelte";
  import { toast } from "../../lib/state/ui.svelte";
  import FileIcon from "../FileIcon.svelte";

  let { items, close }: { items: Item[]; close: () => void } = $props();
  const one = $derived(items.length === 1 ? items[0] : null);
  let folder = $state<{ bytes: number; files: number; dirs: number } | null>(null);
  let sums = $state<{ sha256: string; xxh3: string } | null>(null);
  let hashing = $state(false);

  $effect(() => {
    const dirs = items.filter((i) => i.isDir);
    if (!dirs.length) return;
    Promise.all(dirs.map((d) => api.folderSize(d.path))).then((r) => (folder = r.reduce((a, b) => ({ bytes: a.bytes + b.bytes, files: a.files + b.files, dirs: a.dirs + b.dirs }), { bytes: 0, files: 0, dirs: 0 })));
  });

  const fileBytes = $derived(items.reduce((a, i) => a + (i.isDir ? 0 : i.size), 0));

  function hash() {
    if (!one) return;
    hashing = true;
    runTask(t("Checksum {name}", { name: one.name }), () => api.checksums(one.path), (r: { sha256: string; xxh3: string }) => {
      sums = r;
      hashing = false;
    });
  }

  function copy(t: string) {
    void navigator.clipboard.writeText(t);
    toast("Copied", { ttl: 1200 });
  }
</script>

<div class="head">
  {#if one}<FileIcon item={one} size={56} thumb />{/if}
  <div>
    <h3 class="ellipsis">{one ? one.name : t("{n} items", { n: items.length })}</h3>
    <span class="muted">{one ? kindLabel(one.kind, one.name) : ""}</span>
  </div>
</div>

<dl>
  <dt>{t("Size")}</dt>
  <dd class="mono">{size(fileBytes + (folder?.bytes ?? 0))} {folder ? `· ${t("{n} files", { n: folder.files })}, ${t("{n} folders", { n: folder.dirs })}` : items.some((i) => i.isDir) ? `· ${t("measuring…")}` : ""}</dd>
  {#if one}
    <dt>{t("Location")}</dt>
    <dd class="sel">{one.path} <button class="btn ghost icon-btn" aria-label={t("Copy path")} onclick={() => copy(one.path)}><Copy size={13} /></button></dd>
    <dt>{t("Modified")}</dt>
    <dd>{dateFull(one.modified)}</dd>
    <dt>{t("Created")}</dt>
    <dd>{dateFull(one.created)}</dd>
    <dt>{t("Attributes")}</dt>
    <dd>{[one.hidden && "hidden", one.system && "system", one.link && "link", one.offline && "online-only"].filter(Boolean).join(", ") || "—"}</dd>
    {#if !one.isDir}
      <dt>{t("Checksums")}</dt>
      <dd>
        {#if sums}
          <div class="sum"><span class="faint">{t("SHA-256")}</span><code class="sel">{sums.sha256}</code><button class="btn ghost icon-btn" aria-label={t("Copy SHA-256")} onclick={() => copy(sums!.sha256)}><Copy size={13} /></button></div>
          <div class="sum"><span class="faint">{t("XXH3")}</span><code class="sel">{sums.xxh3}</code><button class="btn ghost icon-btn" aria-label={t("Copy XXH3")} onclick={() => copy(sums!.xxh3)}><Copy size={13} /></button></div>
        {:else}
          <button class="btn" disabled={hashing} onclick={hash}>{hashing ? t("Computing…") : t("Compute SHA-256 / XXH3")}</button>
        {/if}
      </dd>
    {/if}
  {/if}
</dl>

<div class="btns">
  <span class="grow"></span>
  <button class="btn primary" onclick={close}>{t("Done")}</button>
</div>

<style>
  .head {
    display: flex;
    gap: 14px;
    align-items: center;
    margin-bottom: 14px;
  }
  .head > div {
    min-width: 0;
  }
  h3 {
    margin: 0;
    font: 600 18px var(--font-display);
  }
  dl {
    display: grid;
    grid-template-columns: 110px 1fr;
    gap: 8px 14px;
    margin: 0;
  }
  dt {
    color: var(--text-3);
  }
  dd {
    margin: 0;
    min-width: 0;
    word-break: break-all;
  }
  .sel {
    user-select: text;
  }
  .sum {
    display: grid;
    grid-template-columns: 60px 1fr 30px;
    align-items: center;
    gap: 8px;
  }
  code {
    font: 11.5px var(--font-mono);
    word-break: break-all;
  }
  .btns {
    display: flex;
    gap: 8px;
    margin-top: 18px;
  }
  .grow {
    flex: 1;
  }
</style>
