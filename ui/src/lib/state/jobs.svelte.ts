// File-op jobs and background tasks, fed by backend events.

import { api, on } from "../ipc/api";
import type { BatchResult, Conflict, JobProgress, JobSpec, TaskEvent } from "../ipc/types";
import { parent } from "../paths";
import { settings } from "./settings.svelte";
import { activePane } from "./tabs.svelte";
import { errorToast, toast, ui } from "./ui.svelte";

export interface TaskView extends TaskEvent {
  label: string;
}

export const jobs = $state({
  list: [] as JobProgress[],
  conflicts: [] as Conflict[],
  tasks: [] as TaskView[],
});

const taskLabels = new Map<number, string>();
const taskDone = new Map<number, (r: unknown) => void>();

export function activeCount() {
  return jobs.list.filter((j) => !isFinal(j.state)).length + jobs.tasks.filter((t) => t.state === "running").length;
}

export const isFinal = (s: string) => s === "done" || s === "failed" || s === "cancelled";

export async function initJobs() {
  ui.history = await api.historyState();
  await on.ops((e) => {
    if (e.type === "progress") {
      const p = e.data;
      const i = jobs.list.findIndex((j) => j.id === p.id);
      if (i < 0) jobs.list = [...jobs.list, p];
      else jobs.list[i] = p;
      if (!isFinal(p.state) && (p.kind === "copy" || p.kind === "move")) ui.opsOpen = true;
      if (isFinal(p.state)) finished(p);
    } else if (e.type === "conflict") {
      jobs.conflicts = [...jobs.conflicts, e.data];
    } else {
      ui.history = e.data;
    }
  });
  await on.task((e) => {
    const label = taskLabels.get(e.id) ?? e.kind;
    const i = jobs.tasks.findIndex((t) => t.id === e.id);
    const v: TaskView = { ...(i >= 0 ? jobs.tasks[i] : {}), ...e, label };
    if (i < 0) jobs.tasks = [...jobs.tasks, v];
    else jobs.tasks[i] = v;
    if (e.state !== "running") {
      const cb = taskDone.get(e.id);
      taskDone.delete(e.id);
      if (e.state === "done") {
        cb?.(e.result);
        const r = e.result as BatchResult | undefined;
        if (r && Array.isArray(r.outputs)) taskToast(label, r);
      } else if (e.state === "failed") toast(`${label} failed: ${e.error}`, { kind: "error", ttl: 8000 });
      setTimeout(() => (jobs.tasks = jobs.tasks.filter((t) => t.id !== e.id)), 2500);
    }
  });
}

function taskToast(label: string, r: BatchResult) {
  const first = r.outputs[0];
  if (r.errors.length) toast(`${label}: ${r.outputs.length} done, ${r.errors.length} failed — ${r.errors[0]}`, { kind: "error", ttl: 9000 });
  else
    toast(`${label}: done`, {
      kind: "ok",
      action: first
        ? { label: "Show", run: () => { const d = parent(first); if (d) activePane().navigate(d, "push", first); } }
        : undefined,
    });
}

function finished(p: JobProgress) {
  const verb = { copy: "Copied", move: "Moved", delete: "Deleted", deletePermanent: "Deleted permanently" }[p.kind];
  if (p.state === "done") {
    const n = p.filesTotal || p.filesDone;
    toast(`${verb} ${n} item${n === 1 ? "" : "s"}`, {
      kind: "ok",
      action: ui.history.canUndo && p.kind !== "deletePermanent" ? { label: "Undo", run: () => undo() } : undefined,
    });
  } else if (p.state === "failed") {
    toast(`${p.errors.length} problem${p.errors.length === 1 ? "" : "s"}: ${p.errors[0] ?? ""}`, { kind: "error", ttl: 9000 });
  }
  setTimeout(() => {
    jobs.list = jobs.list.filter((j) => j.id !== p.id);
    if (!jobs.list.length && !jobs.tasks.length) ui.opsOpen = false;
  }, 3000);
}

export function submit(spec: JobSpec) {
  return api.submit({ verify: settings.verifyCopies, ...spec });
}

/** Start a background task; `label` is shown in the ops panel. */
export async function runTask<R = unknown>(label: string, start: () => Promise<number>, done?: (r: R) => void) {
  try {
    const id = await start();
    taskLabels.set(id, label);
    if (done) taskDone.set(id, done as (r: unknown) => void);
    ui.opsOpen = true;
    const t = jobs.tasks.find((x) => x.id === id);
    if (t) t.label = label;
    return id;
  } catch (e) {
    errorToast(e);
    return -1;
  }
}

export async function undo() {
  try {
    ui.history = await api.undo();
  } catch (e) {
    errorToast(e);
  }
}

export async function redo() {
  try {
    ui.history = await api.redo();
  } catch (e) {
    errorToast(e);
  }
}
