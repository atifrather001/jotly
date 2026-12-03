# ADR 002: SolidJS + TypeScript + Vite frontend

## Status
Accepted

## Context
The brief mandates SolidJS for small runtime and fine-grained reactivity, TypeScript, Vite. No heavy UI kits; plain CSS with design tokens from section 6.

## Decision
Frontend: SolidJS + TypeScript + Vite, plain CSS generated from `packages/ui-tokens`, Lucide icons (ISC), virtualized long lists.

## Consequences
- Small JS bundle, fine-grained reactivity.
- No React/Vue overhead.
- Virtualization implemented manually or with a small solid primitive.
