// Single entry point for backend calls.
//
// Inside the Tauri shell every call goes to the Rust commands via IPC.
// When the UI is opened in a plain browser (e.g. `npm run dev` without Tauri,
// or UI tests), calls are served by an in-memory demo backend persisted to
// localStorage so the interface stays fully usable for development.

import { invoke as tauriInvoke } from '@tauri-apps/api/core';

export const isTauri = (): boolean =>
  typeof window !== 'undefined' && !!(window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;

export async function call<T = unknown>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (isTauri()) return tauriInvoke<T>(cmd, args);
  const { mockInvoke } = await import('./mock');
  return mockInvoke(cmd, args) as Promise<T>;
}

/** Human readable message from a thrown IPC error. */
export function errorMessage(e: unknown): string {
  if (typeof e === 'string') return e;
  if (e instanceof Error) return e.message;
  try {
    return JSON.stringify(e);
  } catch {
    return String(e);
  }
}
