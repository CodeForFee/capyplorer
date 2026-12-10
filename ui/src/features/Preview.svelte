<!-- Renders any file for Quick Look and the preview pane. -->
<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { FileArchive, Folder } from "@lucide/svelte";
  import { date, kindLabel, size as fmtSize } from "../lib/format";
  import { api, previewUrl } from "../lib/ipc/api";
  import type { ArchiveEntry, Item, TextPreview } from "../lib/ipc/types";
  import { extOf } from "../lib/format";
  import FileIcon from "./FileIcon.svelte";

  let { item, compact = false }: { item: Item; compact?: boolean } = $props();

  const ext = $derived(extOf(item.name));
  // Formats Chromium renders itself; everything else image-like goes through WIC.
  const webImage = $derived(["png", "jpg", "jpeg", "jfif", "gif", "webp", "bmp", "ico", "svg", "avif"].includes(ext));
  const webVideo = $derived(["mp4", "m4v", "webm", "mov", "mkv"].includes(ext));
  const webAudio = $derived(["mp3", "wav", "ogg", "opus", "flac", "m4a", "aac"].includes(ext));
  const mode = $derived(
    item.isDir ? "folder"
    : item.offline ? "info"
    : item.kind === "image" ? (webImage ? "image" : "decoded")
    : webVideo ? "video"
    : webAudio ? "audio"
    : item.kind === "pdf" ? "pdf"
    : item.kind === "font" && ext !== "woff2" ? "font"
    : item.kind === "archive" ? "archive"
    : ext === "md" || ext === "markdown" ? "markdown"
    : item.kind === "code" || item.kind === "text" || item.size < 512 * 1024 ? "text"
    : "info",
  );

  let text = $state<TextPreview | null>(null);
  let html = $state<string>("");
  let archive = $state<ArchiveEntry[] | null>(null);
  let folder = $state<{ bytes: number; files: number; dirs: number } | null>(null);
  let dims = $state<{ width: number; height: number } | null>(null);
  let err = $state<string | null>(null);
  let fontFamily = $state("");

  $effect(() => {
    const it = item;
    const m = mode;
    text = null;
    html = "";
    archive = null;
    folder = null;
    dims = null;
    err = null;
    let live = true;
    if (m === "text" || m === "markdown") {
      api.previewText(it.path).then(async (t) => {
        if (!live) return;
        text = t;
        if (m === "markdown" && !t.binary) {
          const { marked } = await import("marked");
          if (live) html = await marked.parse(t.text);
        } else if (t.lang && !t.binary && t.text.length < 200_000) {
          const hljs = (await import("highlight.js/lib/common")).default;
          if (!live) return;
          try {
            html = hljs.getLanguage(t.lang) ? hljs.highlight(t.text, { language: t.lang }).value : hljs.highlightAuto(t.text).value;
          } catch {
            html = "";
          }
        }
      }).catch((e) => live && (err = String(e)));
    } else if (m === "archive") {
      api.archiveList(it.path).then((a) => live && (archive = a)).catch((e) => live && (err = String(e)));
    } else if (m === "folder") {
      api.folderSize(it.path).then((f) => live && (folder = f)).catch(() => {});
    } else if (m === "image" || m === "decoded") {
      api.imageInfo(it.path).then((d) => live && (dims = d)).catch(() => {});
    } else if (m === "font") {
      const fam = `qlfont-${Math.random().toString(36).slice(2)}`;
      const face = new FontFace(fam, `url("${previewUrl(it.path)}")`);
      face.load().then((f) => { if (!live) return; document.fonts.add(f); fontFamily = fam; }).catch((e) => live && (err = String(e)));
    }
    return () => (live = false);
  });

  // Markdown runs in a sandboxed iframe: no scripts, no access to the app.
  const mdDoc = $derived(
    `<!doctype html><meta charset="utf-8"><style>body{font:14px/1.6 "Segoe UI Variable Text","Segoe UI",sans-serif;color:#222;padding:20px 28px;max-width:860px;margin:auto}@media(prefers-color-scheme:dark){body{color:#ddd}a{color:#8ab4ff}}pre,code{font-family:"Cascadia Mono",Consolas,monospace;background:rgba(127,127,127,.15);border-radius:6px}pre{padding:10px;overflow:auto}code{padding:1px 4px}img{max-width:100%}table{border-collapse:collapse}td,th{border:1px solid rgba(127,127,127,.3);padding:4px 8px}</style>${html}`,
  );
</script>

<div class="preview" class:compact>
  {#if err}
    <div class="center"><FileIcon {item} size={96} /><p class="faint">{err}</p></div>
  {:else if mode === "image" || mode === "decoded"}
    <div class="media">
      <img src={previewUrl(item.path, mode === "decoded")} alt={item.name} style="view-transition-name: ql-hero" draggable="false" />
    </div>
  {:else if mode === "video"}
    <div class="media">
      <!-- svelte-ignore a11y_media_has_caption -->
      <video src={previewUrl(item.path)} controls autoplay={!compact} muted={compact} preload="metadata"></video>
    </div>
  {:else if mode === "audio"}
    <div class="center">
      <FileIcon {item} size={compact ? 72 : 128} thumb />
      <audio src={previewUrl(item.path)} controls autoplay={!compact}></audio>
    </div>
  {:else if mode === "pdf"}
    <iframe class="doc" src={previewUrl(item.path)} title={item.name}></iframe>
  {:else if mode === "markdown" && html}
    <iframe class="doc light" sandbox="" srcdoc={mdDoc} title={item.name}></iframe>
  {:else if mode === "font" && fontFamily}
    <div class="font" style:font-family={fontFamily}>
      <div class="big">{t("Aa Bb Cc")}</div>
      <div>{t("The quick brown fox jumps over the lazy dog")}</div>
      <div>{t("Tiếng Việt: Chú chó nâu nhanh nhẹn nhảy qua")}</div>
      <div class="mono-sample">0123456789 !@#$%&amp;*()</div>
    </div>
  {:else if mode === "archive" && archive}
    <div class="list">
      <div class="list-head"><FileArchive size={16} /> {t("{n} entries", { n: archive.length })} · {t("{s} unpacked", { s: fmtSize(archive.reduce((a, e) => a + e.size, 0)) })}</div>
      {#each archive.slice(0, 2000) as e}
        <div class="row"><span class="ellipsis" class:dir={e.isDir}>{e.name}</span><span class="mono faint">{e.isDir ? "" : fmtSize(e.size)}</span></div>
      {/each}
    </div>
  {:else if (mode === "text" || mode === "markdown") && text}
    {#if text.binary}
      <div class="center"><FileIcon {item} size={96} /><p class="faint">{t("Binary file")} · {fmtSize(item.size)}</p></div>
    {:else}
      <pre class="code">{#if html}{@html html}{:else}{text.text}{/if}{#if text.truncated}<span class="faint">{"\n"}… ({t("preview limited to 256 KB")})</span>{/if}</pre>
    {/if}
  {:else if mode === "folder"}
    <div class="center">
      <Folder size={compact ? 64 : 112} strokeWidth={1.2} class="faint" />
      {#if folder}<p class="muted">{fmtSize(folder.bytes)} · {t("{n} files", { n: folder.files })} · {t("{n} folders", { n: folder.dirs })}</p>{:else}<p class="faint">{t("Measuring…")}</p>{/if}
    </div>
  {:else}
    <div class="center">
      <FileIcon {item} size={compact ? 72 : 128} thumb />
      <p class="muted">{kindLabel(item.kind, item.name)} · {fmtSize(item.size)}</p>
      {#if item.offline}<p class="faint">{t("Online-only file: not downloaded for preview")}</p>{/if}
    </div>
  {/if}

  {#if !compact}
    <div class="meta">
      <span class="ellipsis"><b>{item.name}</b></span>
      <span class="faint">{kindLabel(item.kind, item.name)}{dims ? ` · ${dims.width}×${dims.height}` : ""} · {item.isDir ? "" : fmtSize(item.size) + " · "}{date(item.modified)}</span>
    </div>
  {/if}
</div>

<style>
  .preview {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
  .media,
  .center {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 14px;
    padding: 12px;
  }
  .media img,
  .media video {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    border-radius: var(--r-m);
    box-shadow: var(--shadow-2);
    background: repeating-conic-gradient(rgb(128 128 128 / 0.12) 0 25%, transparent 0 50%) 0 0 / 16px 16px;
  }
  audio {
    width: min(420px, 90%);
  }
  .doc {
    flex: 1;
    border: 0;
    width: 100%;
    border-radius: var(--r-m);
    background: transparent;
  }
  .doc.light {
    background: rgb(255 255 255 / 0.04);
  }
  .code {
    flex: 1;
    margin: 0;
    overflow: auto;
    padding: 14px 16px;
    font: 12.5px/1.55 var(--font-mono);
    white-space: pre-wrap;
    word-break: break-word;
    user-select: text;
    tab-size: 4;
  }
  .font {
    flex: 1;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 12px;
    padding: 24px;
    font-size: 22px;
    user-select: text;
  }
  .font .big {
    font-size: 72px;
    line-height: 1;
  }
  .list {
    flex: 1;
    overflow: auto;
    padding: 8px 12px;
  }
  .list-head {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 6px 4px 10px;
    color: var(--text-2);
  }
  .row {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    padding: 3px 4px;
    border-radius: 4px;
  }
  .row:nth-child(odd) {
    background: var(--glass-1);
  }
  .dir {
    font-weight: 600;
  }
  .meta {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 10px 16px 14px;
    border-top: 1px solid var(--stroke);
  }
  /* Inside the preview pane: fill the stage, no floating card. */
  .compact .media {
    padding: 0;
  }
  .compact .media img,
  .compact .media video {
    width: 100%;
    height: 100%;
    border-radius: 0;
    box-shadow: none;
    background: none;
  }
  .compact .code {
    font-size: 11.5px;
    padding: 10px 12px;
  }
  .compact .center p {
    text-align: center;
    padding: 0 8px;
  }
  /* highlight.js tokens mapped to our palette */
  .code :global(.hljs-keyword),
  .code :global(.hljs-built_in) {
    color: #c678dd;
  }
  .code :global(.hljs-string),
  .code :global(.hljs-attr) {
    color: #98c379;
  }
  .code :global(.hljs-number),
  .code :global(.hljs-literal) {
    color: #d19a66;
  }
  .code :global(.hljs-comment) {
    color: var(--text-3);
    font-style: italic;
  }
  .code :global(.hljs-title),
  .code :global(.hljs-function) {
    color: #61afef;
  }
  .code :global(.hljs-type),
  .code :global(.hljs-tag),
  .code :global(.hljs-name) {
    color: #e5c07b;
  }
  :global([data-theme="light"]) .code :global(.hljs-string) {
    color: #2f7d32;
  }
</style>
