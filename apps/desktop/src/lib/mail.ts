// Helpers for leaving Jotly: emailing a note (mailto) and opening links from notes.

/**
 * Longest mailto link we hand to the OS. Outlook and the Windows mail handler
 * cut links at roughly 2,000 characters, so long notes are shortened to fit
 * and the full text goes to the clipboard instead.
 */
export const MAILTO_LIMIT = 1900;

const TRUNCATION_NOTE =
  '\n\n[…] This note was too long to send by email link. The full text is on your clipboard: paste it here to replace this message.';

/** Percent-encode for a mailto field; line breaks become CRLF as RFC 6068 asks. */
function enc(s: string): string {
  return encodeURIComponent(s.replace(/\r\n?/g, '\n')).replace(/%0A/g, '%0D%0A');
}

function mailtoFor(subject: string, body: string): string {
  return `mailto:?subject=${enc(subject)}&body=${enc(body)}`;
}

/** Build a mailto link with the note's title and text, shortening the body when it would not fit. */
export function buildMailto(subject: string, body: string, limit = MAILTO_LIMIT): { url: string; truncated: boolean } {
  const subj = subject.trim() || 'Note from Jotly';
  const full = mailtoFor(subj, body);
  if (full.length <= limit) return { url: full, truncated: false };
  // Longest prefix of the body that still fits (binary search on characters),
  // never ending in half of an emoji (a lone high surrogate can't be encoded).
  const prefix = (n: number) => {
    const p = body.slice(0, n);
    return /[\uD800-\uDBFF]$/.test(p) ? p.slice(0, -1) : p;
  };
  let lo = 0;
  let hi = body.length;
  while (lo < hi) {
    const mid = Math.ceil((lo + hi) / 2);
    if (mailtoFor(subj, prefix(mid) + TRUNCATION_NOTE).length <= limit) lo = mid;
    else hi = mid - 1;
  }
  const cut = prefix(lo);
  return { url: mailtoFor(subj, cut.trimEnd() + TRUNCATION_NOTE), truncated: true };
}

/**
 * Turn a link's href into something the browser or mail app can open:
 * "www.x.com" → https, bare email address → mailto. Returns null for
 * anything that is not a web or mail link (files, javascript:, app schemes).
 */
export function normalizeLinkHref(href: string): string | null {
  const h = href.trim();
  if (!h) return null;
  if (/^(https?:\/\/|mailto:)/i.test(h)) return h;
  if (/^[a-z][a-z0-9+.-]*:/i.test(h)) return null;
  if (/^[^\s@/]+@[^\s@/]+\.[^\s@/]+$/.test(h)) return `mailto:${h}`;
  if (/^[^\s/]+\.[^\s/]+/.test(h)) return `https://${h.replace(/^\/+/, '')}`;
  return null;
}

export const isMac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.userAgent);

/** "Cmd" on a Mac, "Ctrl" elsewhere. */
export const modKeyName = isMac ? 'Cmd' : 'Ctrl';
