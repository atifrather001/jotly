import { onMount } from 'solid-js';

/**
 * A thin vertical drag handle that resizes the pane to its left by setting a
 * CSS variable (e.g. --sidebar-width) on <html>. The width is remembered in
 * localStorage. Double-click resets to the default; arrow keys resize too.
 */
export function ResizeHandle(props: {
  cssVar: string;
  storageKey: string;
  min: number;
  max: number;
  label: string;
}) {
  let el!: HTMLDivElement;
  const root = () => document.documentElement;
  const clamp = (w: number) => Math.round(Math.min(props.max, Math.max(props.min, w)));
  const current = () =>
    parseFloat(getComputedStyle(root()).getPropertyValue(props.cssVar)) || props.min;

  const apply = (w: number, save: boolean) => {
    const v = clamp(w);
    root().style.setProperty(props.cssVar, `${v}px`);
    el?.setAttribute('aria-valuenow', String(v));
    if (save) localStorage.setItem(props.storageKey, String(v));
  };

  const reset = () => {
    root().style.removeProperty(props.cssVar);
    localStorage.removeItem(props.storageKey);
    el?.setAttribute('aria-valuenow', String(Math.round(current())));
  };

  onMount(() => {
    const saved = Number(localStorage.getItem(props.storageKey));
    if (saved > 0) apply(saved, false);
    else el.setAttribute('aria-valuenow', String(Math.round(current())));
  });

  const onPointerDown = (e: PointerEvent) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const rtl = getComputedStyle(el).direction === 'rtl';
    const startX = e.clientX;
    const startW = current();
    el.setPointerCapture(e.pointerId);
    el.classList.add('dragging');
    document.body.classList.add('col-resizing');
    const move = (ev: PointerEvent) => {
      const dx = ev.clientX - startX;
      apply(startW + (rtl ? -dx : dx), false);
    };
    const up = (ev: PointerEvent) => {
      el.releasePointerCapture(ev.pointerId);
      el.classList.remove('dragging');
      document.body.classList.remove('col-resizing');
      el.removeEventListener('pointermove', move);
      el.removeEventListener('pointerup', up);
      el.removeEventListener('pointercancel', up);
      apply(current(), true);
    };
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
    el.addEventListener('pointercancel', up);
  };

  const onKeyDown = (e: KeyboardEvent) => {
    const step = e.shiftKey ? 40 : 10;
    const rtl = getComputedStyle(el).direction === 'rtl';
    if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
      e.preventDefault();
      const grow = (e.key === 'ArrowRight') !== rtl;
      apply(current() + (grow ? step : -step), true);
    } else if (e.key === 'Home') {
      e.preventDefault();
      apply(props.min, true);
    } else if (e.key === 'End') {
      e.preventDefault();
      apply(props.max, true);
    }
  };

  return (
    <div
      ref={el}
      class="resize-handle"
      role="separator"
      aria-orientation="vertical"
      aria-label={props.label}
      aria-valuemin={props.min}
      aria-valuemax={props.max}
      tabindex="0"
      title="Drag to resize · double-click to reset"
      onPointerDown={onPointerDown}
      onDblClick={reset}
      onKeyDown={onKeyDown}
    />
  );
}
