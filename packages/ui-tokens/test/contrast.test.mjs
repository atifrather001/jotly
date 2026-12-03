// Automated WCAG 2.2 AA contrast test over the design tokens.
//
// Every token pair the UI actually uses is checked against the AA threshold
// (4.5:1 for normal text, 3:1 for large text / UI components). Highlight tints
// are composited over their theme background and checked against body text.
//
// Run with: node --test packages/ui-tokens/test

import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const here = dirname(fileURLToPath(import.meta.url));
const tokens = JSON.parse(readFileSync(join(here, '..', 'src', 'tokens.json'), 'utf8'));

const AA_TEXT = 4.5;
const AA_LARGE = 3.0;

function rgb(hex) {
  const m = String(hex).match(/^#([0-9a-fA-F]{6})$/);
  if (!m) throw new Error(`bad hex: ${hex}`);
  return [parseInt(m[1].slice(0, 2), 16), parseInt(m[1].slice(2, 4), 16), parseInt(m[1].slice(4, 6), 16)];
}

function channelLum(c) {
  const s = c / 255;
  return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
}

function luminance([r, g, b]) {
  return 0.2126 * channelLum(r) + 0.7152 * channelLum(g) + 0.0722 * channelLum(b);
}

function contrast(hexA, hexB) {
  const la = luminance(rgb(hexA));
  const lb = luminance(rgb(hexB));
  const [hi, lo] = la >= lb ? [la, lb] : [lb, la];
  return (hi + 0.05) / (lo + 0.05);
}

/** Alpha-composite `fg` over `bg` at `alpha`. */
function blend(fgHex, bgHex, alpha) {
  const f = rgb(fgHex);
  const b = rgb(bgHex);
  const out = f.map((c, i) => Math.round(c * alpha + b[i] * (1 - alpha)));
  return '#' + out.map((c) => c.toString(16).padStart(2, '0')).join('');
}

function theme(name) {
  const t = {};
  for (const [k, v] of Object.entries(tokens.color)) t[k] = v[name];
  return t;
}

// Pairs the UI uses, with the required threshold.
const TEXT_PAIRS = [
  ['fg', 'bg', AA_TEXT],
  ['fg', 'surface', AA_TEXT],
  ['fgMuted', 'bg', AA_TEXT],
  ['fgMuted', 'surface', AA_TEXT],
  ['accentText', 'bg', AA_TEXT],
  ['accentText', 'surface', AA_TEXT],
  ['accentFg', 'accentStrong', AA_TEXT],
  ['accentFg', 'destructiveStrong', AA_TEXT],
  // Large text / UI components (primary button fill, icons, focus rings).
  ['accentFg', 'accent', AA_LARGE],
  ['accent', 'bg', AA_LARGE],
  ['accent', 'surface', AA_LARGE],
  ['destructive', 'bg', AA_LARGE],
];

for (const themeName of ['dark', 'light']) {
  const t = theme(themeName);
  for (const [fg, bg, min] of TEXT_PAIRS) {
    test(`${themeName}: ${fg} on ${bg} >= ${min}:1`, () => {
      const ratio = contrast(t[fg], t[bg]);
      assert.ok(ratio >= min, `${fg} on ${bg} = ${ratio.toFixed(2)} (< ${min})`);
    });
  }
}

test('editor highlight tints keep body text readable in both themes', () => {
  for (const themeName of ['dark', 'light']) {
    const t = theme(themeName);
    for (const h of tokens.editorHighlights) {
      const tinted = blend(h.color, t.surface, h.alpha);
      const ratio = contrast(t.fg, tinted);
      assert.ok(ratio >= AA_TEXT, `${themeName}/${h.name}: fg on tint = ${ratio.toFixed(2)}`);
    }
  }
});

test('contrast() sanity checks', () => {
  assert.equal(Math.round(contrast('#FFFFFF', '#000000')), 21);
  assert.equal(Math.round(contrast('#FFFFFF', '#FFFFFF')), 1);
});
