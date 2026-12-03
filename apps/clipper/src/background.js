// Service worker: clip orchestration, loopback delivery, server fallback,
// and the offline queue.

import { enqueue, flushQueue, loadQueue } from './queue.js';

const SETTINGS_KEY = 'jotly_settings';
const DEFAULT_SETTINGS = {
  loopbackPort: null,
  token: null,
  serverUrl: null,
  serverToken: null,
};

async function getSettings() {
  const data = await chrome.storage.local.get(SETTINGS_KEY);
  return { ...DEFAULT_SETTINGS, ...(data[SETTINGS_KEY] || {}) };
}

async function setSettings(patch) {
  const s = await getSettings();
  const next = { ...s, ...patch };
  await chrome.storage.local.set({ [SETTINGS_KEY]: next });
  return next;
}

/** Ask the active tab's content script to build the clip payload. */
async function buildClipFromTab(tabId, mode, extra) {
  return new Promise((resolve, reject) => {
    chrome.tabs.sendMessage(tabId, { type: 'jotly:build-clip', mode, extra }, (resp) => {
      if (chrome.runtime.lastError) {
        reject(new Error(chrome.runtime.lastError.message));
      } else if (!resp || !resp.ok) {
        reject(new Error(resp?.error || 'clip extraction failed'));
      } else {
        resolve(resp.clip);
      }
    });
  });
}

/** Deliver a clip to the desktop app over the loopback channel. */
async function deliverLoopback(clip, settings) {
  if (!settings.loopbackPort || !settings.token) return false;
  try {
    const resp = await fetch(`http://127.0.0.1:${settings.loopbackPort}/clip`, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        'X-Jotly-Token': settings.token,
      },
      body: JSON.stringify(clip),
    });
    return resp.ok;
  } catch {
    return false;
  }
}

/** Deliver a clip to the sync server (signed-in fallback). */
async function deliverServer(clip, settings) {
  if (!settings.serverUrl || !settings.serverToken) return false;
  try {
    const resp = await fetch(`${settings.serverUrl.replace(/\/$/, '')}/clip`, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        Authorization: `Bearer ${settings.serverToken}`,
      },
      body: JSON.stringify(clip),
    });
    return resp.ok;
  } catch {
    return false;
  }
}

/** Try loopback, then server. Returns true when delivered. */
async function deliver(clip) {
  const settings = await getSettings();
  if (await deliverLoopback(clip, settings)) return true;
  if (await deliverServer(clip, settings)) return true;
  return false;
}

/** Clip a tab: build → deliver → queue on failure. */
export async function clipTab(tabId, mode = 'article', extra = undefined) {
  const clip = await buildClipFromTab(tabId, mode, extra);
  if (await deliver(clip)) {
    return { ok: true, queued: false, mode };
  }
  const queued = await enqueue(clip);
  return { ok: true, queued: true, mode, queueLength: queued };
}

/** Flush the offline queue (called on startup and on a periodic alarm). */
export async function flush() {
  return flushQueue((clip) => deliver(clip));
}

// ── Wiring ────────────────────────────────────────────────────────────────

chrome.runtime.onInstalled.addListener(() => {
  chrome.alarms.create('jotly-flush', { periodInMinutes: 1 });
});

chrome.alarms.onAlarm.addListener((alarm) => {
  if (alarm.name === 'jotly-flush') flush();
});

chrome.runtime.onStartup.addListener(() => {
  flush();
});

chrome.commands.onCommand.addListener(async (command) => {
  if (command === 'clip-article') {
    const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
    if (tab?.id) await clipTab(tab.id, 'article');
  }
});

chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
  if (msg?.type === 'jotly:clip') {
    clipTab(msg.tabId, msg.mode, msg.extra)
      .then((r) => sendResponse(r))
      .catch((e) => sendResponse({ ok: false, error: String(e) }));
    return true;
  }
  if (msg?.type === 'jotly:settings:get') {
    getSettings().then(sendResponse);
    return true;
  }
  if (msg?.type === 'jotly:settings:set') {
    setSettings(msg.patch).then(sendResponse);
    return true;
  }
  if (msg?.type === 'jotly:pair') {
    // msg: { port, code } -> exchange the pairing code for the token
    (async () => {
      try {
        const resp = await fetch(`http://127.0.0.1:${msg.port}/pair`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ code: msg.code }),
        });
        const body = await resp.json();
        if (resp.ok && body.ok && body.token) {
          await setSettings({ loopbackPort: msg.port, token: body.token });
          sendResponse({ ok: true });
        } else {
          sendResponse({ ok: false, error: 'invalid pairing code' });
        }
      } catch (e) {
        sendResponse({ ok: false, error: String(e) });
      }
    })();
    return true;
  }
  if (msg?.type === 'jotly:queue:list') {
    loadQueue().then((q) => sendResponse({ count: q.length, items: q }));
    return true;
  }
  if (msg?.type === 'jotly:queue:flush') {
    flush().then((r) => sendResponse(r));
    return true;
  }
  return false;
});
