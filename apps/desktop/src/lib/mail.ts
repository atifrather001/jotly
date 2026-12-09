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

export type MailProvider = 'default' | 'gmail' | 'outlook';

/** Longest compose link for webmail; browsers and Google reject much longer GET URLs. */
export const WEBMAIL_LIMIT = 7000;

/** Split "a@x.com, b@y.com; c@z.com" into addresses; null if any looks wrong. */
export function parseRecipients(raw: string): string[] | null {
  const parts = raw.split(/[,;\s]+/).map((s) => s.trim()).filter(Boolean);
  return parts.every((a) => /^[^\s@,;<>"]+@[^\s@,;<>"]+\.[^\s@,;<>"]+$/.test(a)) ? parts : null;
}

function composeUrl(provider: MailProvider, to: string[], subject: string, body: string): string {
  const q = (s: string) => encodeURIComponent(s);
  switch (provider) {
    case 'gmail':
      return `https://mail.google.com/mail/?view=cm&fs=1&to=${q(to.join(','))}&su=${q(subject)}&body=${q(body)}`;
    case 'outlook':
      return `https://outlook.live.com/mail/0/deeplink/compose?to=${q(to.join(','))}&subject=${q(subject)}&body=${q(body)}`;
    default:
      return `mailto:${to.map((a) => q(a).replace(/%40/g, '@')).join(',')}?subject=${enc(subject)}&body=${enc(body)}`;
  }
}

/**
 * Build a link that opens a new email with the note's title and text, in the
 * default mail app (mailto) or in Gmail / Outlook.com in the browser. The body
 * is shortened when the link would be too long for the mail app to accept.
 */
export function buildComposeUrl(
  provider: MailProvider,
  to: string[],
  subject: string,
  body: string,
  limit = provider === 'default' ? MAILTO_LIMIT : WEBMAIL_LIMIT,
): { url: string; truncated: boolean } {
  const subj = subject.trim() || 'Note from Jotly';
  const full = composeUrl(provider, to, subj, body);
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
    if (composeUrl(provider, to, subj, prefix(mid) + TRUNCATION_NOTE).length <= limit) lo = mid;
    else hi = mid - 1;
  }
  return { url: composeUrl(provider, to, subj, prefix(lo).trimEnd() + TRUNCATION_NOTE), truncated: true };
}

/** Build a mailto link with the note's title and text (no recipient). */
export function buildMailto(subject: string, body: string, limit = MAILTO_LIMIT): { url: string; truncated: boolean } {
  return buildComposeUrl('default', [], subject, body, limit);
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
