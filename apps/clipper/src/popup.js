// Popup: choose a clip mode, add a comment, and send the clip to Jotly.

let mode = 'article';

const $ = (sel) => document.querySelector(sel);

function setStatus(text) {
  $('#status').textContent = text;
}

function showResult(text, isError = false) {
  const el = $('#result');
  el.hidden = false;
  el.textContent = text;
  el.classList.toggle('error', isError);
}

async function activeTab() {
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  return tab;
}

async function refreshQueue() {
  const resp = await chrome.runtime.sendMessage({ type: 'jotly:queue:list' });
  const count = resp?.count || 0;
  $('#queue-count').textContent = count ? `${count} queued` : 'All synced';
}

for (const btn of document.querySelectorAll('.mode')) {
  btn.addEventListener('click', () => {
    mode = btn.dataset.mode;
    for (const b of document.querySelectorAll('.mode')) b.classList.toggle('active', b === btn);
  });
}

$('#save').addEventListener('click', async () => {
  const tab = await activeTab();
  if (!tab?.id) {
    showResult('No active tab.', true);
    return;
  }
  setStatus('clipping…');
  try {
    const resp = await chrome.runtime.sendMessage({
      type: 'jotly:clip',
      tabId: tab.id,
      mode,
      extra: { comment: $('#comment').value },
    });
    if (!resp?.ok) throw new Error(resp?.error || 'clip failed');
    showResult(resp.queued ? 'Saved offline — will sync when Jotly is reachable.' : 'Clipped to Jotly.');
    setStatus('');
    await refreshQueue();
  } catch (e) {
    showResult(String(e), true);
    setStatus('');
  }
});

$('#options-link').addEventListener('click', (e) => {
  e.preventDefault();
  chrome.runtime.openOptionsPage();
});

refreshQueue();
