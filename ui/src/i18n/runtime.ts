/**
 * The interface language at run time. The choice (`chosen`) is `null` for «follow the system» (the browser language)
 * or a locale. The daemon stores the choice in its setting `language` (`auto` or a locale id) and reports it in the
 * status, so the window, a second window and the terminal share one language; `localStorage` only keeps the last
 * choice so that the page does not flash in another language while the first status is on its way.
 */
import { useSyncExternalStore } from 'react';
import { createT, englishMessages, isLocale, loadMessages, matchLocale, type Locale, type MessageKey, type Params, type Translate } from './index';

const KEY = 'vwb-locale';

export interface LocaleState {
  /** The language the interface is shown in. */
  locale: Locale;
  /** The explicit choice; `null` means «follow the system». */
  chosen: Locale | null;
  t: Translate;
}

let state: LocaleState = { locale: 'en', chosen: null, t: createT('en', englishMessages) };
const listeners = new Set<() => void>();

function publish(next: LocaleState): void {
  state = next;
  listeners.forEach((fn) => fn());
}

export function getLocaleState(): LocaleState {
  return state;
}

function subscribe(fn: () => void): () => void {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

function storedChoice(): Locale | null {
  try {
    const v = localStorage.getItem(KEY);
    return isLocale(v) ? v : null;
  } catch {
    return null;
  }
}

function storeChoice(locale: Locale | null): void {
  try {
    if (locale) localStorage.setItem(KEY, locale);
    else localStorage.removeItem(KEY);
  } catch {
    // private mode: the choice still applies for this page
  }
}

/** The language of the browser: the first supported entry of `navigator.languages`. */
export function browserLocale(): Locale {
  const langs = typeof navigator === 'undefined' ? [] : navigator.languages?.length ? navigator.languages : [navigator.language];
  return matchLocale(langs.filter(Boolean));
}

let loading = 0;
/** A language pinned by `initLocale(forced)`: the daemon does not move it (tests check one language). */
let pinned = false;

/** Loads the dictionary and switches the interface; a slower earlier load never overrides a later one. */
async function apply(chosen: Locale | null): Promise<void> {
  const locale = chosen ?? browserLocale();
  const ticket = ++loading;
  const dict = await loadMessages(locale);
  if (ticket !== loading) return;
  publish({ locale, chosen, t: createT(locale, dict) });
  if (typeof document !== 'undefined') document.documentElement.lang = locale;
}

/** Before the first render: the cached choice or the browser language. `forced` pins a language (tests). */
export function initLocale(forced?: Locale): Promise<void> {
  pinned = forced !== undefined;
  return apply(forced ?? storedChoice());
}

/** The setting `language` of the daemon (`auto` or a locale id) as the window shows it. It wins over the device cache. */
export function applyDaemonLanguage(setting: string | null | undefined): Promise<void> {
  if (pinned) return Promise.resolve();
  const chosen = isLocale(setting) ? setting : null;
  const s = state;
  if (chosen === s.chosen && s.locale === (chosen ?? browserLocale())) return Promise.resolve();
  storeChoice(chosen);
  return apply(chosen);
}

/** The choice in Settings, applied at once; saving it in the daemon is the caller's job. */
export function chooseLocale(locale: Locale | null): Promise<void> {
  storeChoice(locale);
  return apply(locale);
}

/** The value for the daemon setting `language`. */
export function languageSetting(chosen: Locale | null): string {
  return chosen ?? 'auto';
}

export const currentLocale = (): Locale => state.locale;

/** `t()` outside React (toasts, actions): the current language at the moment of the call. */
export function t(key: MessageKey, params?: Params): string {
  return state.t(key, params);
}

/** A key that comes from data (a table, the daemon), not checked by the compiler. */
export function tText(key: string, params?: Params): string {
  return state.t.text(key, params);
}

/** `t` for components: re-renders when the language changes. */
export function useT(): Translate {
  return useSyncExternalStore(subscribe, () => state.t);
}

/** The current locale state for components (the language picker). */
export function useLocale(): LocaleState {
  return useSyncExternalStore(subscribe, () => state);
}

const cache = new Map<string, Intl.DateTimeFormat | Intl.NumberFormat | Intl.RelativeTimeFormat | Intl.ListFormat>();

function cached<T extends Intl.DateTimeFormat | Intl.NumberFormat | Intl.RelativeTimeFormat | Intl.ListFormat>(
  kind: string,
  options: object,
  make: (l: Locale) => T,
): T {
  const locale = currentLocale();
  const key = `${kind}|${locale}|${JSON.stringify(options)}`;
  let f = cache.get(key) as T | undefined;
  if (!f) {
    f = make(locale);
    cache.set(key, f);
  }
  return f;
}

/** Dates, numbers, lists and relative time in the current language. */
export const fmt = {
  date: (value: Date | number, options: Intl.DateTimeFormatOptions = { dateStyle: 'medium' }) =>
    cached('date', options, (l) => new Intl.DateTimeFormat(l, options)).format(value),
  number: (value: number, options: Intl.NumberFormatOptions = {}) => cached('number', options, (l) => new Intl.NumberFormat(l, options)).format(value),
  relative: (value: number, unit: Intl.RelativeTimeFormatUnit, options: Intl.RelativeTimeFormatOptions = { numeric: 'auto' }) =>
    cached('relative', options, (l) => new Intl.RelativeTimeFormat(l, options)).format(value, unit),
  list: (items: string[], options: Intl.ListFormatOptions = { style: 'long', type: 'conjunction' }) =>
    cached('list', options, (l) => new Intl.ListFormat(l, options)).format(items),
};
