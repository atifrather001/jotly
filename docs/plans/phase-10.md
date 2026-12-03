# Phase 10 Plan: Polish, accessibility, packaging, release

## Scope
Onboarding, localization scaffolding, accessibility audit, icons, DMG/MSI/EXE
signing and notarization config, auto-update, docs, release notes.

## Files / crates touched
- `packages/ui-tokens/test/contrast.test.mjs` — automated WCAG 2.2 AA contrast
  test over every token pair the UI uses.
- `packages/i18n/en.json` + `en-x-pseudo.json` — strings + pseudo-locale (RTL).
- `apps/desktop/src/i18n.ts` — tiny lookup + `dir`/pseudo support.
- `apps/desktop/src/views/Onboarding.tsx` — 3-step first run.
- `apps/desktop/src/components/Shortcuts.tsx` — `?` cheat sheet.
- Accessibility: skip link, aria-labels on icon buttons, reduced-transparency
  media query, keyboard list navigation.
- `apps/desktop/src-tauri/entitlements.plist` — hardened-runtime entitlements.
- `apps/desktop/src-tauri/tauri.conf.json` — DMG background, MSI/NSIS, updater.
- `apps/desktop/src-tauri/icons/tray-icon.png` — monochrome tray template.
- `docs/user/*` — user guide.
- `docs/release.md` — signing/notarization/update procedure.
- `CHANGELOG.md` — phase entry.

## Acceptance criteria
- Signed & notarized DMG passes Gatekeeper on a clean Mac (procedure + config;
  signing requires CI secrets, documented in `docs/release.md`).
- Signed MSI and EXE install without "unknown publisher" (Authenticode config).
- All section-2 budgets pass in CI (bench job).
- Automated contrast test passes.

## Notes
Code signing/notarization cannot be exercised without Apple/Windows certificates
and CI secrets; the pipeline is configured and documented, and the local build
verifies the unsigned artifacts and the contrast/accessibility gates.
