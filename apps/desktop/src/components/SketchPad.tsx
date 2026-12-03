import { createSignal, onMount } from 'solid-js';
import { useApp } from '../stores/app';

/**
 * Simple vector ink block: draw with the pen (or highlighter), erase, then
 * save the strokes as an SVG attachment. High-DPI aware.
 */
export function SketchPad({ app, noteId }: { app: ReturnType<typeof useApp>; noteId: string }) {
  let canvas!: HTMLCanvasElement;
  let ctx: CanvasRenderingContext2D | null = null;
  const [color, setColor] = createSignal('#6E8137');
  const [width, setWidth] = createSignal(2);
  const [erasing, setErasing] = createSignal(false);
  const [drawing, setDrawing] = createSignal(false);
  let strokes: { color: string; width: number; points: [number, number][] }[] = [];
  let current: { color: string; width: number; points: [number, number][] } | null = null;

  onMount(() => {
    ctx = canvas.getContext('2d');
    const dpr = window.devicePixelRatio || 1;
    canvas.width = canvas.clientWidth * dpr;
    canvas.height = 220 * dpr;
    if (ctx) {
      ctx.scale(dpr, dpr);
      ctx.fillStyle = 'transparent';
      ctx.fillRect(0, 0, canvas.clientWidth, 220);
      ctx.lineCap = 'round';
      ctx.lineJoin = 'round';
    }
  });

  function pos(e: PointerEvent): [number, number] {
    const rect = canvas.getBoundingClientRect();
    return [e.clientX - rect.left, e.clientY - rect.top];
  }

  function start(e: PointerEvent) {
    e.preventDefault();
    setDrawing(true);
    current = { color: erasing() ? 'rgba(0,0,0,0)' : color(), width: erasing() ? 18 : width(), points: [pos(e)] };
  }
  function move(e: PointerEvent) {
    if (!drawing() || !current || !ctx) return;
    const p = pos(e);
    current.points.push(p);
    redraw();
  }
  function end() {
    if (current && current.points.length > 0) strokes.push(current);
    current = null;
    setDrawing(false);
    redraw();
  }

  function redraw() {
    if (!ctx) return;
    ctx.clearRect(0, 0, canvas.clientWidth, 220);
    const all = [...strokes, ...(current ? [current] : [])];
    for (const s of all) {
      ctx.strokeStyle = s.color;
      ctx.lineWidth = s.width;
      ctx.beginPath();
      s.points.forEach(([x, y], i) => (i === 0 ? ctx!.moveTo(x, y) : ctx!.lineTo(x, y)));
      ctx.stroke();
    }
  }

  function toSvg(): string {
    const paths = strokes
      .map((s) => {
        const d = s.points.map(([x, y], i) => `${i === 0 ? 'M' : 'L'}${x.toFixed(1)},${y.toFixed(1)}`).join(' ');
        return `<path d="${d}" fill="none" stroke="${s.color}" stroke-width="${s.width}" stroke-linecap="round" stroke-linejoin="round"/>`;
      })
      .join('');
    return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${canvas.clientWidth} 220">${paths}</svg>`;
  }

  async function save() {
    if (strokes.length === 0) return;
    const svg = toSvg();
    const bytes = new TextEncoder().encode(svg);
    const stamp = new Date().toISOString().replace(/[:.]/g, '-');
    await app.addAttachment(noteId, `sketch-${stamp}.svg`, 'image/svg+xml', Array.from(bytes));
    strokes = [];
    redraw();
  }

  return (
    <div class="card" style={{ 'margin-top': '12px' }}>
      <div class="flex items-center justify-between mb-2">
        <div class="font-medium text-sm">Sketch</div>
        <div class="flex items-center gap-2">
          <input type="color" value={color()} onInput={(e) => { setColor(e.currentTarget.value); setErasing(false); }} />
          <input type="range" min="1" max="10" value={width()} onInput={(e) => setWidth(Number(e.currentTarget.value))} />
          <button class={`btn btn-sm ${erasing() ? 'btn-primary' : 'btn-ghost'}`} onClick={() => setErasing((v) => !v)}>
            Eraser
          </button>
          <button class="btn btn-sm btn-primary" onClick={save}>Save sketch</button>
        </div>
      </div>
      <canvas
        ref={canvas}
        style={{ width: '100%', height: '220px', background: 'var(--surface-2)', 'border-radius': '8px', 'touch-action': 'none' }}
        onPointerDown={start}
        onPointerMove={move}
        onPointerUp={end}
        onPointerLeave={end}
      />
    </div>
  );
}
