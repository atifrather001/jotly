// Tiny i18n helper: dot-key lookup, `{placeholder}` interpolation, RTL + pseudo
// locale support. Strings live in packages/i18n (imported as JSON at build time
// or fetched at runtime); this module keeps a bundled default.

import en from '../../../packages/i18n/en.json';
import pseudo from '../../../packages/i18n/en-x-pseudo.json';

export type Locale = 'en' | 'en-x-pseudo' | 'pseudo-rtl';

const BUNDLED: Record<string, Record<string, string>> = {
  en: en as Record<string, string>,
  'en-x-pseudo': pseudo as Record<string, string>,
};

const RTL_LOCALES = new Set(['ar', 'he', 'fa', 'ur', 'ps', 'dv', 'pseudo-rtl']);

let current: Locale = 'en';
let dict: Record<string, string> = BUNDLED.en;

/** Set the active locale and apply document direction. */
export function setLocale(locale: Locale) {
  current = locale;
  dict = BUNDLED[locale] || BUNDLED.en;
  if (typeof document !== 'undefined') {
    document.documentElement.dir = RTL_LOCALES.has(locale) ? 'rtl' : 'ltr';
    document.documentElement.lang = locale;
  }
}

export function locale(): Locale {
  return current;
}

export function isRtl(): boolean {
  return RTL_LOCALES.has(current);
}

/**
 * Translate `key`, interpolating `{name}` placeholders. Unknown keys fall back
 * to the key itself so missing strings are visible in QA rather than blank.
 */
export function t(key: string, vars?: Record<string, string | number>): string {
  const raw = dict[key] ?? BUNDLED.en[key] ?? key;
  if (!vars) return raw;
  return raw.replace(/\{(\w+)\}/g, (_, name) =>
    vars[name] !== undefined ? String(vars[name]) : `{${name}}`,
  );
}

/** Number of available (bundled) locales. */
export function availableLocales(): string[] {
  return Object.keys(BUNDLED);
}
