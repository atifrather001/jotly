// HTML / text helpers shared by the editor, list previews and templates.

export function escapeHtml(s: string): string {
  return s
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

/** Plain text from HTML (block elements become newlines). */
export function htmlToText(html: string): string {
  if (!html) return '';
  if (typeof DOMParser !== 'undefined') {
    const doc = new DOMParser().parseFromString(`<div>${html}</div>`, 'text/html');
    const root = doc.body.firstElementChild as HTMLElement;
    const blocks = 'P,DIV,LI,H1,H2,H3,H4,H5,H6,TR,BLOCKQUOTE,PRE';
    root.querySelectorAll('br').forEach((br) => br.replaceWith('\n'));
    root.querySelectorAll(blocks).forEach((el) => el.append('\n'));
    root.querySelectorAll('li[data-checked]').forEach((li) =>
      li.prepend(li.getAttribute('data-checked') === 'true' ? '[x] ' : '[ ] '),
    );
    return (root.textContent ?? '').replace(/\n{3,}/g, '\n\n').trim();
  }
  return html.replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ').trim();
}

/** Plain text (legacy bodies) to paragraph HTML. */
export function textToHtml(text: string): string {
  if (!text) return '';
  return text
    .split('\n')
    .map((l) => (l ? `<p>${escapeHtml(l)}</p>` : '<p></p>'))
    .join('');
}

/** First ~N chars of meaningful text for list previews. */
export function snippet(text: string, n = 140): string {
  const t = (text || '').replace(/\[(x| )\]\s/g, '').replace(/\s+/g, ' ').trim();
  return t.length > n ? t.slice(0, n - 1) + '…' : t;
}

/** "Just now", "5 min ago", "Yesterday", or a short date. */
export function relativeTime(iso: string): string {
  const d = new Date(iso);
  if (isNaN(d.getTime())) return '';
  const diff = (Date.now() - d.getTime()) / 1000;
  if (diff < 45) return 'Just now';
  if (diff < 3600) return `${Math.round(diff / 60)} min ago`;
  const today = new Date();
  const sameDay = d.toDateString() === today.toDateString();
  if (sameDay) return d.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' });
  const y = new Date(today);
  y.setDate(today.getDate() - 1);
  if (d.toDateString() === y.toDateString()) return 'Yesterday';
  const sameYear = d.getFullYear() === today.getFullYear();
  return d.toLocaleDateString(undefined, sameYear ? { month: 'short', day: 'numeric' } : { year: 'numeric', month: 'short', day: 'numeric' });
}
