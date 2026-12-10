<!-- Visual settings: preview tiles for theme, swatches for color, switches for on/off. -->
<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { Languages, RefreshCw, ArrowDownUp, EyeOff, FolderTree, HardDrive, Monitor, Moon, Palette, Pin, Search, ShieldCheck, Sparkles, Sun, Trash2, X, Zap } from "@lucide/svelte";
  import { api } from "../../lib/ipc/api";
  import { settings } from "../../lib/state/settings.svelte";
  import { errorToast, toast, ui } from "../../lib/state/ui.svelte";
  import Switch from "../Switch.svelte";
  import { checkForUpdates, installUpdate, updater } from "../../lib/state/update.svelte";

  let { close }: { close: () => void } = $props();
  let isDefault = $state(false);
  let winAccent = $state<string | null>(null);
  $effect(() => {
    api.defaultManagerGet().then((v) => (isDefault = v));
    api.accentColor().then((c) => (winAccent = c));
  });

  const themes = [
    { id: "light", label: "Light" as const, icon: Sun },
    { id: "dark", label: "Dark", icon: Moon },
    { id: "system", label: "Auto", icon: Monitor },
  ] as const;
  const swatches = ["#e0894a", "#e5484d", "#d6409f", "#8e4ec6", "#3e63dd", "#0091ff", "#12a594", "#30a46c", "#f5a524", "#6f6e77"];

  function pickAccent(c: string | null) {
    if (c === null) settings.useWindowsAccent = true;
    else {
      settings.useWindowsAccent = false;
      settings.accent = c;
    }
  }
  const currentAccent = $derived(settings.useWindowsAccent ? null : settings.accent);

  async function setDefault(v: boolean) {
    try {
      await api.defaultManagerSet(v);
      isDefault = v;
      toast(v ? t("Folders now open in Capyplorer (Win+E too)") : t("Explorer is the default again"), { kind: "ok" });
    } catch (e) {
      isDefault = !v;
      errorToast(e);
    }
  }

  async function installIndexer() {
    try {
      if (await api.installIndexer()) toast(t("Instant search enabled"), { kind: "ok" });
    } catch (e) {
      errorToast(e);
    }
  }
</script>

<div class="head">
  <h2>{t("Settings")}</h2>
  <button class="btn ghost icon-btn" aria-label={t("Close")} onclick={close}><X size={16} /></button>
</div>

<section class="card" style:--d="0ms">
  <h3><Palette size={15} /> {t("Appearance")}</h3>
  <div class="themes">
    {#each themes as th}
      <button class="theme" class:on={settings.theme === th.id} onclick={() => (settings.theme = th.id)}>
        <div class="mini {th.id}">
          <div class="mside"></div>
          <div class="mmain"><i></i><i></i><i class="sel"></i><i></i></div>
        </div>
        <span><th.icon size={13} /> {t(th.label)}</span>
      </button>
    {/each}
  </div>

  <div class="row">
    <div class="txt"><b><Languages size={13} /> {t("Language")}</b><small>{t("Auto follows your Windows language")}</small></div>
    <div class="seg">
      {#each [["system", t("Auto")], ["en", "English"], ["vi", "Tiếng Việt"]] as [v, l]}
        <button class:on={settings.language === v} onclick={() => (settings.language = v as typeof settings.language)}>{l}</button>
      {/each}
    </div>
  </div>
  <div class="row">
    <div class="txt"><b>{t("Accent color")}</b><small>{t("Selection and highlights")}</small></div>
    <div class="swatches">
      {#if winAccent}
        <button class="sw win" class:on={settings.useWindowsAccent} style:background={winAccent} title={t("Same as Windows")} aria-label={t("Windows accent")} onclick={() => pickAccent(null)}>W</button>
      {/if}
      {#each swatches as c}
        <button class="sw" class:on={currentAccent === c} style:background={c} aria-label="Accent {c}" onclick={() => pickAccent(c)}></button>
      {/each}
    </div>
  </div>
  <div class="row">
    <div class="txt"><b>{t("See-through window")}</b><small>{t("Your wallpaper softly tints the window edges")}</small></div>
    <Switch label="See-through window" checked={settings.backdrop !== "none"} onchange={(v) => (settings.backdrop = v ? "mica" : "none")} />
  </div>
  <div class="row">
    <div class="txt"><b><Sparkles size={13} /> {t("Animations")}</b><small>{t("Smooth transitions between folders, menus and dialogs")}</small></div>
    <Switch label="Animations" checked={settings.motion === "full"} onchange={(v) => (settings.motion = v ? "full" : "reduced")} />
  </div>
  <div class="row">
    <div class="txt"><b>{t("Thumbnail size")}</b><small>{t("In grid view")}</small></div>
    <div class="size">
      <input type="range" min="72" max="220" step="4" bind:value={settings.gridSize} />
      <div class="thumbdemo" style:width="{settings.gridSize / 3}px" style:height="{settings.gridSize / 3}px"></div>
    </div>
  </div>
</section>

<section class="card" style:--d="40ms">
  <h3><FolderTree size={15} /> {t("Browsing")}</h3>
  <div class="row">
    <div class="txt"><b><EyeOff size={13} /> {t("Show hidden files")}</b><small>{t("Files Windows hides by default · Ctrl+H")}</small></div>
    <Switch label="Show hidden files" bind:checked={settings.showHidden} />
  </div>
  <div class="row">
    <div class="txt"><b>{t("Folders first")}</b><small>{t("Keep folders above files when sorting")}</small></div>
    <Switch label="Folders first" bind:checked={settings.foldersFirst} />
  </div>
  <div class="row">
    <div class="txt"><b><Trash2 size={13} /> {t("Ask before deleting")}</b><small>{t("Deleted files go to the Recycle Bin and can be undone anyway")}</small></div>
    <Switch label="Ask before deleting" bind:checked={settings.confirmDelete} />
  </div>
  <div class="row">
    <div class="txt"><b><ArrowDownUp size={13} /> {t("Double-check copies")}</b><small>{t("Compare every copied file with the original (slower)")}</small></div>
    <Switch label="Double-check copies" bind:checked={settings.verifyCopies} />
  </div>
</section>

<section class="card" style:--d="80ms">
  <h3><Search size={15} /> {t("Search")}</h3>
  <div class="row">
    <div class="txt">
      <b>{t("{n} files indexed", { n: ui.index?.files ?? 0 })}</b>
      <small>{ui.index?.state === "ready" ? t("Ready") : t("Indexing…")} · {t("press")} <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Space</kbd> {t("anywhere to search")}</small>
    </div>
    <button class="btn" onclick={() => api.indexRebuild()}>{t("Re-scan")}</button>
  </div>
  {#if ui.index && !ui.index.serviceAvailable}
    <div class="row hint">
      <div class="txt"><b><Zap size={13} /> {t("Make search instant")}</b><small>{t("Reads file names straight from the disk, like Everything. Asks for admin once.")}</small></div>
      <button class="btn primary" onclick={installIndexer}>{t("Turn on")}</button>
    </div>
  {/if}
</section>

<section class="card" style:--d="120ms">
  <h3><RefreshCw size={15} /> {t("Updates")}</h3>
  <div class="row">
    <div class="txt">
      <b>Capyplorer {updater.version}</b>
      <small>
        {#if updater.state === "checking"}{t("Checking…")}
        {:else if updater.state === "available"}{t("Version {v} is ready to install", { v: updater.next?.version ?? "" })}
        {:else if updater.state === "downloading"}{t("Downloading {p}%", { p: Math.round(updater.progress * 100) })}
        {:else if updater.state === "installing"}{t("Installing — Capyplorer will restart")}
        {:else if updater.state === "uptodate"}{t("You're on the latest version")}
        {:else if updater.state === "error"}{t("Couldn't reach GitHub:")} {updater.error}
        {:else}{t("Updates come from GitHub Releases and are signature-checked")}{/if}
      </small>
    </div>
    {#if updater.state === "available"}
      <button class="btn primary" onclick={installUpdate}>Install & restart</button>
    {:else}
      <button class="btn" disabled={updater.state === "checking" || updater.state === "downloading" || updater.state === "installing"} onclick={() => checkForUpdates()}>{t("Check now")}</button>
    {/if}
  </div>
  {#if updater.state === "downloading"}
    <div class="progress"><i style:width="{updater.progress * 100}%"></i></div>
  {/if}
  {#if updater.state === "available" && updater.next?.notes}
    <pre class="notes">{updater.next.notes}</pre>
  {/if}
  <div class="row">
    <div class="txt"><b>{t("Check automatically")}</b><small>{t("Quietly looks for a new version each time Capyplorer starts")}</small></div>
    <Switch label="Check for updates automatically" bind:checked={settings.autoUpdate} />
  </div>
</section>

<section class="card" style:--d="160ms">
  <h3><HardDrive size={15} /> {t("System")}</h3>
  <div class="row">
    <div class="txt"><b><Pin size={13} /> {t("Stay ready in the tray")}</b><small>{t("Closing hides the window so it opens instantly next time")}</small></div>
    <Switch label="Stay ready in the tray" bind:checked={settings.closeToTray} />
  </div>
  <div class="row">
    <div class="txt"><b><ShieldCheck size={13} /> {t("Use Capyplorer for all folders")}</b><small>{t("Folders and Win+E open here. Turn off anytime.")}</small></div>
    <Switch label="Use Capyplorer for all folders" checked={isDefault} onchange={setDefault} />
  </div>
</section>

<style>
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 12px;
  }
  h2 {
    margin: 0;
    font: 600 20px var(--font-display);
  }
  .card {
    padding: 14px 16px 4px;
    margin-bottom: 12px;
    border-radius: 16px;
    background: var(--surface-2);
    animation: rise var(--t-slow) var(--ease-spring) both;
    animation-delay: var(--d);
  }
  h3 {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 0 10px;
    font: 600 13px var(--font-ui);
    color: var(--text-2);
  }
  .themes {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 10px;
    margin-bottom: 8px;
  }
  .theme {
    all: unset;
    display: flex;
    flex-direction: column;
    gap: 6px;
    align-items: center;
    padding: 6px;
    border-radius: 12px;
    border: 2px solid transparent;
    transition: border-color var(--t-mid), transform var(--t-mid) var(--ease-spring);
  }
  .theme:hover {
    transform: translateY(-2px);
  }
  .theme:active {
    transform: scale(0.97);
  }
  .theme.on {
    border-color: var(--accent);
  }
  .theme span {
    display: inline-flex;
    gap: 5px;
    align-items: center;
    font-size: 12.5px;
  }
  .mini {
    width: 100%;
    height: 70px;
    border-radius: 8px;
    display: flex;
    overflow: hidden;
    border: 1px solid var(--stroke-strong);
  }
  .mini.light {
    background: #eef0f4;
  }
  .mini.dark {
    background: #1d1f25;
  }
  .mini.system {
    background: linear-gradient(110deg, #eef0f4 50%, #1d1f25 50%);
  }
  .mside {
    width: 26%;
  }
  .mmain {
    flex: 1;
    margin: 6px 6px 6px 0;
    border-radius: 5px;
    padding: 6px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .light .mmain {
    background: #fff;
  }
  .dark .mmain {
    background: #2a2d35;
  }
  .system .mmain {
    background: linear-gradient(110deg, #fff 45%, #2a2d35 45%);
  }
  .mmain i {
    height: 6px;
    border-radius: 3px;
    background: rgb(128 128 128 / 0.35);
  }
  .mmain i.sel {
    background: var(--accent);
    transition: background var(--t-mid);
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 10px 0;
    border-top: 1px solid var(--stroke);
  }
  .row.hint {
    background: rgb(var(--accent-rgb) / 0.08);
    margin: 0 -16px;
    padding: 10px 16px;
  }
  .txt {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .txt b {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-weight: 500;
  }
  small {
    font-size: 12px;
    color: var(--text-3);
  }
  .seg {
    display: flex;
    padding: 3px;
    border-radius: 10px;
    background: var(--track);
  }
  .seg button {
    all: unset;
    padding: 5px 12px;
    border-radius: 8px;
    font-size: 12.5px;
    color: var(--text-2);
    transition: background var(--t-mid), color var(--t-fast);
  }
  .seg button.on {
    background: var(--surface);
    color: var(--text);
    font-weight: 600;
    box-shadow: 0 1px 3px rgb(0 0 0 / 0.12);
  }
  .swatches {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    justify-content: flex-end;
  }
  .sw {
    all: unset;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    font: 700 10px var(--font-ui);
    color: #fff;
    box-shadow: inset 0 0 0 1px rgb(0 0 0 / 0.15);
    transition: transform var(--t-mid) var(--ease-spring), box-shadow var(--t-mid);
  }
  .sw:hover {
    transform: scale(1.15);
  }
  .sw.on {
    box-shadow: 0 0 0 2px var(--glass-1), 0 0 0 4px var(--text);
  }
  .size {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .size input {
    accent-color: var(--accent);
  }
  .notes {
    max-height: 140px;
    overflow: auto;
    margin: 0 0 10px;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--surface);
    font: 12px/1.5 var(--font-ui);
    white-space: pre-wrap;
    user-select: text;
  }
  .progress {
    margin-bottom: 10px;
  }
  .thumbdemo {
    border-radius: 6px;
    background: linear-gradient(135deg, rgb(var(--accent-rgb) / 0.9), rgb(var(--accent-rgb) / 0.4));
    transition: width var(--t-mid) var(--ease-spring), height var(--t-mid) var(--ease-spring);
  }
</style>
