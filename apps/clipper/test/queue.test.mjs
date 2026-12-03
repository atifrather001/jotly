// Offline-queue tests with a minimal chrome.storage shim.
//
// Run with: node --test apps/clipper/test

import test from 'node:test';
import assert from 'node:assert/strict';

// ── chrome.storage.local shim ─────────────────────────────────────────────
const store = new Map();
globalThis.chrome = {
  storage: {
    local: {
      async get(key) {
        if (key == null) return Object.fromEntries(store);
        return { [key]: store.get(key) };
      },
      async set(obj) {
        for (const [k, v] of Object.entries(obj)) store.set(k, v);
      },
    },
  },
};

const { enqueue, loadQueue, removeAt, clearQueue, flushQueue } = await import('../src/queue.js');

test('enqueue and load', async () => {
  await clearQueue();
  await enqueue({ title: 'a', url: 'https://e/a', text: 'A' });
  await enqueue({ title: 'b', url: 'https://e/b', text: 'B' });
  const q = await loadQueue();
  assert.equal(q.length, 2);
  assert.equal(q[0].title, 'a');
  assert.ok(q[0].queued_at, 'queued_at recorded');
});

test('removeAt and clearQueue', async () => {
  await clearQueue();
  await enqueue({ title: 'a' });
  await enqueue({ title: 'b' });
  await removeAt(0);
  const q = await loadQueue();
  assert.deepEqual(q.map((x) => x.title), ['b']);
  await clearQueue();
  assert.equal((await loadQueue()).length, 0);
});

test('flushQueue delivers successes and keeps failures', async () => {
  await clearQueue();
  await enqueue({ title: 'ok', deliver: true });
  await enqueue({ title: 'fail', deliver: false });
  await enqueue({ title: 'boom', deliver: 'throw' });

  const seen = [];
  const result = await flushQueue(async (clip) => {
    seen.push(clip.title);
    if (clip.deliver === 'throw') throw new Error('network');
    return clip.deliver === true;
  });

  assert.deepEqual(seen, ['ok', 'fail', 'boom']);
  assert.equal(result.delivered, 1);
  assert.equal(result.remaining, 2);
  const q = await loadQueue();
  assert.deepEqual(q.map((x) => x.title), ['fail', 'boom']);
});

test('flushQueue is safe on an empty queue', async () => {
  await clearQueue();
  const r = await flushQueue(async () => true);
  assert.equal(r.delivered, 0);
  assert.equal(r.remaining, 0);
});
