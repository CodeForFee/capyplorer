<!-- One dialog for every conversion; offers what makes sense for the selection. -->
<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { save } from "@tauri-apps/plugin-dialog";
  import { Download, FileImage, FileText, Film, Music } from "@lucide/svelte";
  import { api } from "../../lib/ipc/api";
  import type { FfmpegStatus, ImgFormat, Item, MediaPreset } from "../../lib/ipc/types";
  import { join, parent } from "../../lib/paths";
  import { runTask } from "../../lib/state/jobs.svelte";
  import { confirm } from "../../lib/state/ui.svelte";

  let { items, close }: { items: Item[]; close: () => void } = $props();

  const images = $derived(items.filter((i) => i.kind === "image"));
  const media = $derived(items.filter((i) => i.kind === "video" || i.kind === "audio"));
  const pdfs = $derived(items.filter((i) => i.kind === "pdf"));
  const dir = $derived(parent(items[0].path) ?? "");

  type Tab = "image" | "media" | "pdf";
  let tab = $state<Tab>("image");
  $effect.pre(() => {
    tab = images.length ? "image" : media.length ? "media" : "pdf";
  });

  // images
  let format = $state<ImgFormat>("webp");
  let quality = $state(82);
  let maxW = $state<number | undefined>();
  let maxH = $state<number | undefined>();
  const lossy = $derived(["jpeg", "webp", "avif"].includes(format));

  function convertImages() {
    close();
    runTask(t("Convert {n} image(s) to {f}", { n: images.length, f: format.toUpperCase() }), () =>
      api.convertImages(images.map((i) => i.path), { format, quality, maxWidth: maxW || undefined, maxHeight: maxH || undefined }),
    );
  }

  async function imagesToPdf() {
    const out = await save({ defaultPath: join(dir, "Images.pdf"), filters: [{ name: "PDF", extensions: ["pdf"] }] });
    if (!out) return;
    close();
    runTask(t("Images → PDF"), () => api.imagesToPdf(images.map((i) => i.path), out));
  }

  // media
  let preset = $state<MediaPreset>("mp4");
  let start = $state<number | undefined>();
  let end = $state<number | undefined>();
  let ff = $state<FfmpegStatus | null>(null);
  $effect(() => {
    if (media.length) api.ffmpegStatus().then((s) => (ff = s));
  });
  const presets: { id: MediaPreset; label: string; audio?: boolean }[] = [
    { id: "mp4", label: t("MP4 (H.264) — plays everywhere") },
    { id: "compressVideo", label: t("Smaller MP4 (compress)") },
    { id: "webm", label: "WebM (VP9)" },
    { id: "gif", label: t("Animated GIF") },
    { id: "mp3", label: t("MP3 audio"), audio: true },
    { id: "m4a", label: t("M4A / AAC audio"), audio: true },
    { id: "flac", label: t("FLAC (lossless)"), audio: true },
    { id: "wav", label: "WAV", audio: true },
  ];

  async function installFfmpeg() {
    if (!ff) return;
    const ok = await confirm({
      title: t("Download FFmpeg?"),
      body: t("Video and audio conversion uses FFmpeg (free, open source). About {mb} MB will be downloaded from {src}:\n{url}\nThe download is checked against its published SHA-256 before anything is installed.", { mb: ff.sizeMb, src: ff.source, url: ff.url }),
      ok: t("Download"),
    });
    if (!ok) return;
    runTask(t("Install FFmpeg"), () => api.ffmpegInstall(), () => api.ffmpegStatus().then((s) => (ff = s)));
  }

  function convertMedia() {
    close();
    runTask(t("Convert {n} file(s) → {f}", { n: media.length, f: preset }), () => api.mediaConvert(media.map((i) => i.path), preset, { start: start || undefined, end: end || undefined }));
  }

  // pdf
  async function mergePdfs() {
    const out = await save({ defaultPath: join(dir, "Merged.pdf"), filters: [{ name: "PDF", extensions: ["pdf"] }] });
    if (!out) return;
    close();
    runTask(t("Merge {n} PDFs", { n: pdfs.length }), () => api.pdfMerge(pdfs.map((i) => i.path), out));
  }
  function splitPdfs() {
    close();
    for (const p of pdfs) runTask(t("Split {name}", { name: p.name }), () => api.pdfSplit(p.path));
  }
</script>

<h3>{t("Convert")}</h3>
<div class="tabs">
  {#if images.length}<button class:on={tab === "image"} onclick={() => (tab = "image")}><FileImage size={14} /> Images ({images.length})</button>{/if}
  {#if media.length}<button class:on={tab === "media"} onclick={() => (tab = "media")}><Film size={14} /> Video & audio ({media.length})</button>{/if}
  {#if pdfs.length}<button class:on={tab === "pdf"} onclick={() => (tab = "pdf")}><FileText size={14} /> PDF ({pdfs.length})</button>{/if}
</div>

{#if !images.length && !media.length && !pdfs.length}
  <p class="muted">{t("Nothing here can be converted. Images, video, audio and PDF are supported; use Compress for any file.")}</p>
{:else if tab === "image"}
  <div class="formats">
    {#each ["webp", "avif", "jpeg", "png", "ico", "bmp", "tiff", "gif"] as f}
      <button class="fmt" class:on={format === f} onclick={() => (format = f as ImgFormat)}>{f.toUpperCase()}</button>
    {/each}
  </div>
  <div class="grid">
    <label>{t("Quality")} <input type="range" min="10" max="100" bind:value={quality} disabled={!lossy} /> <span class="mono">{lossy ? quality : t("lossless")}</span></label>
    <label>{t("Max width")} <input class="field" type="number" placeholder={t("any")} bind:value={maxW} /></label>
    <label>{t("Max height")} <input class="field" type="number" placeholder={t("any")} bind:value={maxH} /></label>
  </div>
  <p class="faint small">{t("Saved next to the originals; nothing is overwritten. Photos are auto-rotated and location/EXIF data is removed. HEIC and camera RAW are read with Windows' own codecs.")}</p>
  <div class="btns">
    <button class="btn" onclick={imagesToPdf}>{t("Combine into one PDF…")}</button>
    <span class="grow"></span>
    <button class="btn" onclick={close}>{t("Cancel")}</button>
    <button class="btn primary" onclick={convertImages}>Convert {images.length}</button>
  </div>
{:else if tab === "media"}
  {#if ff && !ff.installed}
    <div class="need glass">
      <Music size={18} />
      <div>
        <b>{t("FFmpeg is needed for video and audio")}</b>
        <p class="faint small">{t("Kept out of the installer so Capyplorer stays small. One-time download, about {mb} MB.", { mb: ff.sizeMb })}</p>
      </div>
      <button class="btn primary" onclick={installFfmpeg}><Download size={14} /> {t("Get FFmpeg")}</button>
    </div>
  {/if}
  <div class="presets">
    {#each presets as p}
      <label class="preset" class:on={preset === p.id}><input type="radio" bind:group={preset} value={p.id} /> {p.label}</label>
    {/each}
  </div>
  <div class="grid">
    <label>{t("Start (s)")} <input class="field" type="number" min="0" step="0.1" placeholder="0" bind:value={start} /></label>
    <label>{t("End (s)")} <input class="field" type="number" min="0" step="0.1" placeholder={t("end")} bind:value={end} /></label>
  </div>
  <div class="btns">
    <span class="grow"></span>
    <button class="btn" onclick={close}>{t("Cancel")}</button>
    <button class="btn primary" disabled={!ff?.installed} onclick={convertMedia}>{t("Convert {n}", { n: media.length })}</button>
  </div>
{:else}
  <p class="muted">{t("Merge keeps the order you selected. Split writes one PDF per page next to the original.")}</p>
  <div class="btns">
    <span class="grow"></span>
    <button class="btn" onclick={splitPdfs}>{t("Split into pages")}</button>
    <button class="btn primary" disabled={pdfs.length < 2} onclick={mergePdfs}>{t("Merge {n} PDFs…", { n: pdfs.length })}</button>
  </div>
{/if}

<style>
  h3 {
    margin: 0 0 12px;
    font: 600 18px var(--font-display);
  }
  .tabs {
    display: flex;
    gap: 6px;
    margin-bottom: 14px;
  }
  .tabs button,
  .fmt {
    all: unset;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 12px;
    border-radius: 999px;
    background: var(--glass-1);
    border: 1px solid var(--stroke);
    transition: background var(--t-fast), transform var(--t-mid) var(--ease-spring);
  }
  .tabs button.on,
  .fmt.on {
    background: var(--accent);
    color: var(--on-accent);
    border-color: transparent;
  }
  .fmt:active {
    transform: scale(0.94);
  }
  .formats {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-bottom: 14px;
  }
  .grid {
    display: grid;
    grid-template-columns: 1.4fr 1fr 1fr;
    gap: 12px;
  }
  .grid label {
    display: flex;
    flex-direction: column;
    gap: 6px;
    color: var(--text-2);
  }
  .small {
    font-size: 12px;
  }
  .presets {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
    margin-bottom: 14px;
  }
  .preset {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 8px 10px;
    border-radius: 10px;
    border: 1px solid var(--stroke);
  }
  .preset.on {
    border-color: rgb(var(--accent-rgb) / 0.6);
    background: var(--sel);
  }
  .need {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    margin-bottom: 14px;
    border-radius: 14px;
  }
  .need div {
    flex: 1;
  }
  .need p {
    margin: 2px 0 0;
  }
  .btns {
    display: flex;
    gap: 8px;
    margin-top: 16px;
  }
  .grow {
    flex: 1;
  }
</style>
