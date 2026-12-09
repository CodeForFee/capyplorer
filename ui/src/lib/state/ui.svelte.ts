// Global UI state: toasts, menus, dialogs, overlays, shared caches.

import type { Drive, HistoryState, IndexStatus, KnownFolder } from "../ipc/types";
import type { Component } from "svelte";

export interface Toast {
  id: number;
  text: string;
  kind?: "info" | "ok" | "error";
  action?: { label: string; run: () => void };
  ttl?: number;
}

export interface MenuItem {
  label?: string;
  icon?: Component<{ size?: number }>;
  /** Image icon (app icons in "Open with"). */
  img?: string;
  keys?: string;
  danger?: boolean;
  disabled?: boolean;
  run?: () => void;
  submenu?: MenuItem[];
  separator?: boolean;
}

export interface Dialog {
  id: number;
  component: Component<any>;
  props: Record<string, unknown>;
}

let seq = 1;

export const ui = $state({
  toasts: [] as Toast[],
  menu: null as null | { x: number; y: number; items: MenuItem[] },
  dialogs: [] as Dialog[],
  palette: null as null | { mode: "commands" | "search"; query: string },
  quickLook: false,
  opsOpen: false,
  index: null as IndexStatus | null,
  history: { canUndo: false, canRedo: false, undoLabel: null, redoLabel: null } as HistoryState,
  drives: [] as Drive[],
  known: [] as KnownFolder[],
  /** Paths cut to the clipboard (drawn dimmed until pasted). */
  cut: new Set<string>(),
  dropTarget: null as string | null,
  /** Hold feedback ring before the radial convert menu opens. */
  hold: null as null | { x: number; y: number },
  /** Radial convert menu, opened by press-and-hold on a file. */
  radial: null as null | { x: number; y: number; paths: string[]; targets: { id: string; label: string }[] },
});

export function toast(text: string, opts: Omit<Toast, "id" | "text"> = {}) {
  const t: Toast = { id: seq++, text, ttl: 4200, ...opts };
  ui.toasts = [...ui.toasts.slice(-3), t];
  if (t.ttl) setTimeout(() => dismiss(t.id), t.ttl);
  return t.id;
}

export function dismiss(id: number) {
  ui.toasts = ui.toasts.filter((t) => t.id !== id);
}

export function errorToast(e: unknown) {
  toast(String(e instanceof Error ? e.message : e), { kind: "error", ttl: 6000 });
}

export function openMenu(e: { clientX: number; clientY: number }, items: MenuItem[]) {
  ui.menu = { x: e.clientX, y: e.clientY, items };
}

/** Dialog components receive a `close` prop; callers pass everything else. */
export function openDialog<P extends { close: () => void }>(component: Component<P>, props: Omit<P, "close">) {
  const id = seq++;
  ui.dialogs = [...ui.dialogs, { id, component: component as Component<any>, props }];
  return id;
}

export function closeDialog(id?: number) {
  ui.dialogs = id === undefined ? ui.dialogs.slice(0, -1) : ui.dialogs.filter((d) => d.id !== id);
}

/** Promise-based confirm rendered with our own glass dialog. */
export let confirmImpl: (o: { title: string; body?: string; ok?: string; danger?: boolean }) => Promise<boolean> = async () => true;
export function setConfirm(f: typeof confirmImpl) {
  confirmImpl = f;
}
export const confirm = (o: { title: string; body?: string; ok?: string; danger?: boolean }) => confirmImpl(o);

/** Promise-based single-line prompt. */
export let promptImpl: (o: { title: string; value?: string; ok?: string; selectStem?: boolean }) => Promise<string | null> = async () => null;
export function setPrompt(f: typeof promptImpl) {
  promptImpl = f;
}
export const prompt = (o: { title: string; value?: string; ok?: string; selectStem?: boolean }) => promptImpl(o);
