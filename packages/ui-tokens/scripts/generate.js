#!/usr/bin/env node
/**
 * Generate CSS variables from design tokens (packages/ui-tokens/src/tokens.json).
 * Outputs dark.css, light.css, variables.css into packages/ui-tokens/src/generated/.
 */
'use strict';

const fs = require('node:fs');
const path = require('node:path');

const ROOT = path.resolve(__dirname, '..');
const SRC = path.join(ROOT, 'src');
const TOKENS = path.join(SRC, 'tokens.json');
const OUT = path.join(SRC, 'generated');

const tokens = JSON.parse(fs.readFileSync(TOKENS, 'utf8'));
const color = tokens.color;
const effects = tokens.effects;
const typo = tokens.typography;
const shape = tokens.shape;
const spacing = tokens.spacing;
const layout = tokens.layout;
const motion = tokens.motion;
const icons = tokens.icons;

function hexToRgb(hex) {
  const m = String(hex).match(/^#([0-9a-fA-F]{2})([0-9a-fA-F]{2})([0-9a-fA-F]{2})$/);
  if (!m) return null;
  return {
    r: parseInt(m[1], 16),
    g: parseInt(m[2], 16),
    b: parseInt(m[3], 16),
  };
}

function rgba(hex, alpha) {
  const c = hexToRgb(hex);
  if (!c) return hex;
  return `rgba(${c.r}, ${c.g}, ${c.b}, ${alpha})`;
}

function buildTheme(isDark) {
  const key = isDark ? 'dark' : 'light';
  const lines = [];
  lines.push('/* Generated from tokens.json — do not edit by hand */');
  lines.push(isDark ? ':root {' : ':root.theme-light {');
  lines.push('  /* Color */');
  for (const [name, c] of Object.entries(color)) {
    const value = c[key];
    lines.push(`  --color-${name}: ${value};`);
  }
  lines.push(`  --accent-text: ${color.accentText[key]};`);
  lines.push(`  --accent-strong: ${color.accentStrong[key]};`);
  if (color.destructiveStrong) lines.push(`  --destructive-strong: ${color.destructiveStrong[key]};`);
  lines.push('');
  lines.push('  /* Effects */');
  lines.push(`  --gradient-primary: ${effects.gradientPrimary};`);
  lines.push(`  --gradient-surface: ${effects.gradientSurface};`);
  lines.push(`  --glow: ${isDark ? effects.glowDark : effects.glowLight};`);
  lines.push(`  --glass-bg: ${effects.glassBg};`);
  lines.push(`  --glass-border: ${effects.glassBorder};`);
  lines.push(`  --glass-blur: ${effects.glassBlur};`);
  lines.push(`  --accent-alpha-10: ${rgba(color.accent.dark, 0.1)};`);
  lines.push(`  --accent-alpha-20: ${rgba(color.accent.dark, 0.2)};`);
  lines.push(`  --accent-alpha-40: ${rgba(color.accent.dark, 0.4)};`);
  lines.push('');
  lines.push('  /* Typography */');
  lines.push(`  --font-family: "${typo.font}", ${typo.fallback};`);
  lines.push(`  --font-mono: ${typo.mono};`);
  lines.push(`  --fs-caption: ${typo.scale.caption};`);
  lines.push(`  --fs-ui-small: ${typo.scale.uiSmall};`);
  lines.push(`  --fs-ui-default: ${typo.scale.uiDefault};`);
  lines.push(`  --fs-editor-body: ${typo.scale.editorBody};`);
  lines.push(`  --fs-h3: ${typo.scale.h3};`);
  lines.push(`  --fs-h2: ${typo.scale.h2};`);
  lines.push(`  --fs-h1: ${typo.scale.h1};`);
  lines.push(`  --lh-editor: ${typo.lineHeight.editor};`);
  lines.push(`  --lh-ui: ${typo.lineHeight.ui};`);
  lines.push(`  --heading-tracking: ${typo.headingTracking};`);
  lines.push('');
  lines.push('  /* Shape */');
  lines.push(`  --radius: ${shape.radius};`);
  lines.push(`  --radius-input: ${shape.radiusInput};`);
  lines.push(`  --radius-small: ${shape.radiusSmall};`);
  lines.push('');
  lines.push('  /* Layout */');
  lines.push(`  --sidebar-width: ${layout.sidebar};`);
  lines.push(`  --note-list-width: ${layout.noteList};`);
  lines.push('');
  lines.push('  /* Motion */');
  lines.push(`  --motion-fast: ${motion.fast};`);
  lines.push(`  --motion-normal: ${motion.normal};`);
  lines.push('}');
  lines.push('');

  // Semantic aliases
  lines.push(isDark ? ':root {' : ':root.theme-light {');
  lines.push('  /* Semantic aliases */');
  lines.push('  --bg: var(--color-bg);');
  lines.push('  --fg: var(--color-fg);');
  lines.push('  --surface: var(--color-surface);');
  lines.push('  --surface-2: var(--color-surface2);');
  lines.push('  --muted: var(--color-muted);');
  lines.push('  --fg-muted: var(--color-fgMuted);');
  lines.push('  --border: var(--color-border);');
  lines.push('  --input: var(--color-input);');
  lines.push('  --accent: var(--color-accent);');
  lines.push('  --accent-2: var(--color-accent2);');
  lines.push('  --accent-fg: var(--color-accentFg);');
  lines.push('  --ring: var(--color-ring);');
  lines.push('  --destructive: var(--color-destructive);');
  lines.push('  --gradient-primary: var(--gradient-primary);');
  lines.push('  --gradient-surface: var(--gradient-surface);');
  lines.push('  --glow: var(--glow);');
  lines.push('}');
  lines.push('');

  // Editor highlights
  lines.push(isDark ? ':root {' : ':root.theme-light {');
  lines.push('  /* Editor highlight colors (25-35% alpha) */');
  for (const h of tokens.editorHighlights) {
    lines.push(`  --hl-${h.name}: ${rgba(h.color, h.alpha)};`);
  }
  lines.push('}');
  lines.push('');

  return lines.join('\n');
}

function buildBase() {
  const lines = [];
  lines.push('/* Generated base variables — theme agnostic */');
  lines.push(':root {');
  lines.push(`  --spacing-1: ${spacing[0]}px;`);
  lines.push(`  --spacing-2: ${spacing[1]}px;`);
  lines.push(`  --spacing-3: ${spacing[2]}px;`);
  lines.push(`  --spacing-4: ${spacing[3]}px;`);
  lines.push(`  --spacing-5: ${spacing[4]}px;`);
  lines.push(`  --spacing-6: ${spacing[5]}px;`);
  lines.push(`  --icon-stroke: ${icons.stroke};`);
  lines.push('}');
  return lines.join('\n');
}

fs.mkdirSync(OUT, { recursive: true });
fs.writeFileSync(path.join(OUT, 'dark.css'), buildTheme(true));
fs.writeFileSync(path.join(OUT, 'light.css'), buildTheme(false));
fs.writeFileSync(path.join(OUT, 'variables.css'), buildBase());
fs.writeFileSync(path.join(OUT, 'index.ts'),
  "export { default as dark } from './dark.css';\nexport { default as light } from './light.css';\n");

console.log('Generated dark.css, light.css, variables.css in', OUT);
