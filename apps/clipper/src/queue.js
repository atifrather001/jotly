// Persistent offline queue for clips that could not be delivered yet.
//
// Clips are stored in chrome.storage.local (survives service-worker restarts)
// and retried on startup, on a periodic alarm, and when a delivery target
// becomes available.

const QUEUE_KEY = 'jotly_clip_queue';

export async function loadQueue() {
  const data = await chrome.storage.local.get(QUEUE_KEY);
  return Array.isArray(data[QUEUE_KEY]) ? data[QUEUE_KEY] : [];
}

export async function enqueue(clip) {
  const queue = await loadQueue();
  queue.push({ ...clip, queued_at: new Date().toISOString() });
  await chrome.storage.local.set({ [QUEUE_KEY]: queue });
  return queue.length;
}

export async function removeAt(index) {
  const queue = await loadQueue();
  if (index >= 0 && index < queue.length) {
    queue.splice(index, 1);
    await chrome.storage.local.set({ [QUEUE_KEY]: queue });
  }
  return queue;
}

export async function clearQueue() {
  await chrome.storage.local.set({ [QUEUE_KEY]: [] });
}

/**
 * Try to deliver every queued clip with `deliver(clip) -> boolean`.
 * Items are removed only after a successful delivery, so a failure leaves the
 * queue intact and nothing is lost.
 */
export async function flushQueue(deliver) {
  const queue = await loadQueue();
  let delivered = 0;
  const remaining = [];
  for (const clip of queue) {
    let ok = false;
    try {
      ok = await deliver(clip);
    } catch {
      ok = false;
    }
    if (ok) delivered += 1;
    else remaining.push(clip);
  }
  await chrome.storage.local.set({ [QUEUE_KEY]: remaining });
  return { delivered, remaining: remaining.length };
}
