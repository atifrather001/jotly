// Content script: extracts the requested clip from the live page.
//
// It is intentionally stateless. The popup/background asks for a mode, and this
// script returns the extracted payload. Image fetching happens here too, so the
// desktop/​server only ever receives base64 bytes (no hotlinking).

import { extractArticle, extractFullPage, extractSelection, extractBookmark } from './extract.js';

const IMAGE_MARKER = 'data-jotly-clip-image';

function selectionHtml() {
  const sel = window.getSelection();
  if (!sel || sel.rangeCount === 0) return '';
  const div = document.createElement('div');
  for (let i = 0; i < sel.rangeCount; i += 1) {
    div.appendChild(sel.getRangeAt(i).cloneContents());
  }
  return div.innerHTML;
}

function metaDescription() {
  const el = document.querySelector('meta[name="description"], meta[property="og:description"]');
  return el ? el.getAttribute('content') || '' : '';
}

/** Collect and fetch the largest article images as base64 (bounded). */
async function fetchImages(limit = 8, maxBytes = 4 * 1024 * 1024) {
  const images = [];
  const seen = new Set();
  const nodes = Array.from(document.querySelectorAll('article img, main img, img')).slice(0, 40);
  for (const img of nodes) {
    if (images.length >= limit) break;
    const src = img.currentSrc || img.src;
    if (!src || src.startsWith('data:') || seen.has(src)) continue;
    seen.add(src);
    try {
      const resp = await fetch(src, { credentials: 'omit' });
      if (!resp.ok) continue;
      const blob = await resp.blob();
      if (blob.size > maxBytes) continue;
      const buf = await blob.arrayBuffer();
      const bytes = new Uint8Array(buf);
      let binary = '';
      for (let i = 0; i < bytes.length; i += 1) binary += String.fromCharCode(bytes[i]);
      const filename = (src.split('/').pop() || 'image').split('?')[0].slice(0, 80) || 'image';
      images.push({ filename, mime: blob.type || 'application/octet-stream', data: btoa(binary) });
      img.setAttribute(IMAGE_MARKER, '1');
    } catch {
      // Image fetch failures are non-fatal.
    }
  }
  return images;
}

async function buildClip(mode, extra) {
  const html = document.documentElement.outerHTML;
  let extracted;
  if (mode === 'selection') {
    extracted = extractSelection(document.title, selectionHtml());
  } else if (mode === 'bookmark') {
    extracted = extractBookmark(document.title, location.href, metaDescription());
  } else if (mode === 'full') {
    extracted = extractFullPage(html);
  } else {
    extracted = extractArticle(html);
  }

  let images = [];
  if (mode === 'article' || mode === 'full') {
    images = await fetchImages();
  }
  if (mode === 'screenshot') {
    images = extra?.screenshot ? [extra.screenshot] : [];
  }

  return {
    mode,
    title: extracted.title || document.title || 'Clipped page',
    url: location.href,
    text: extracted.text || '',
    html: extracted.html || '',
    images,
    clipped_at: new Date().toISOString(),
  };
}

chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
  if (msg?.type === 'jotly:build-clip') {
    buildClip(msg.mode, msg.extra)
      .then((clip) => sendResponse({ ok: true, clip }))
      .catch((e) => sendResponse({ ok: false, error: String(e) }));
    return true; // async response
  }
  return false;
});
