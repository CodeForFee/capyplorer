// UI language. English strings are the keys; a missing translation falls back
// to English, so nothing ever renders blank. `t()` is reactive: switching the
// language in Settings re-renders every label immediately.

import { settings } from "./state/settings.svelte";
import { vi } from "./i18n/vi";

export type Lang = "en" | "vi";

const dictionaries: Record<Lang, Record<string, string>> = { en: {}, vi };

export function lang(): Lang {
  const s = settings.language;
  if (s === "en" || s === "vi") return s;
  return navigator.language.toLowerCase().startsWith("vi") ? "vi" : "en";
}

/** BCP-47 locale for dates and numbers. */
export function locale(): string {
  return lang() === "vi" ? "vi-VN" : "en-US";
}

/** Translate `s`, replacing `{name}` placeholders with `params`. */
export function t(s: string, params?: Record<string, string | number>): string {
  let out = dictionaries[lang()][s] ?? s;
  if (params) for (const [k, v] of Object.entries(params)) out = out.replaceAll(`{${k}}`, typeof v === "number" ? v.toLocaleString(locale()) : v);
  return out;
}
