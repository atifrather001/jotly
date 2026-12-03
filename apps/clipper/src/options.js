// Options: pairing with the desktop app, sync-server fallback, queue control.

const $ = (sel) => document.querySelector(sel);

async function load() {
  const s = await chrome.runtime.sendMessage({ type: 'jotly:settings:get' });
  if (s?.loopbackPort) $('#port').value = s.loopbackPort;
  if (s?.serverUrl) $('#server').value = s.serverUrl;
  if (s?.serverToken) $('#token').value = s.serverToken;
  refreshQueue();
}

async function refreshQueue() {
  const resp = await chrome.runtime.sendMessage({ type: 'jotly:queue:list' });
  $('#queue-info').textContent = `${resp?.count || 0} clip(s) waiting`;
}

$('#pair').addEventListener('click', async () => {
  const port = Number($('#port').value);
  const code = $('#code').value.trim();
  const status = $('#pair-status');
  if (!port || !code) {
    status.textContent = 'Enter both port and code.';
    return;
  }
  const resp = await chrome.runtime.sendMessage({ type: 'jotly:pair', port, code });
  status.textContent = resp?.ok ? 'Paired ✓' : `Pairing failed: ${resp?.error || 'unknown'}`;
});

$('#save-server').addEventListener('click', async () => {
  await chrome.runtime.sendMessage({
    type: 'jotly:settings:set',
    patch: { serverUrl: $('#server').value.trim(), serverToken: $('#token').value.trim() },
  });
  $('#server-status').textContent = 'Saved ✓';
});

$('#flush').addEventListener('click', async () => {
  const r = await chrome.runtime.sendMessage({ type: 'jotly:queue:flush' });
  $('#queue-info').textContent = `Delivered ${r?.delivered || 0}, ${r?.remaining || 0} remaining`;
});

load();
