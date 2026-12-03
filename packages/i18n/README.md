# i18n

All user-facing strings live in `en.json`, keyed by dot-namespaced ids. The app
ships English first; additional locales are dropped in as sibling JSON files.

## Adding a locale

1. Copy `en.json` to `<locale>.json` (e.g. `de.json`).
2. Translate the values (never the keys).
3. Register the locale in `apps/desktop/src/i18n.ts` (`LOCALES`).

## Pseudo-locale (layout verification)

`en-x-pseudo.json` is generated from `en.json` by accenting characters and padding
strings ~30% longer. Loading it surfaces truncation and overflow bugs without a
translation.

```bash
node -e "..."   # or regenerate with the script in the phase-10 notes
```

## RTL

The app sets `document.documentElement.dir = 'rtl'` when the active locale is in
`RTL_LOCALES`. The pseudo-locale includes a `pseudo-rtl` variant used by the
Playwright layout check to verify mirrored navigation, sidebars and the editor
gutter.

## Rules

- No hard-coded strings in components; always go through `t(key)`.
- Interpolate with `{name}` placeholders (see `search.noResults`).
- Plural forms use `{count}` and the host locale's `Intl.PluralRules`.
