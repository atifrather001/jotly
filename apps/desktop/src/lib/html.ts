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

function inline(s: string): string {
  return escapeHtml(s)
    .replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>')
    .replace(/(^|\W)\*(.+?)\*(?=\W|$)/g, '$1<em>$2</em>')
    .replace(/`(.+?)`/g, '<code>$1</code>')
    .replace(/\[(.+?)\]\((https?:[^)\s]+)\)/g, '<a href="$2">$1</a>');
}

/** Tiny Markdown → HTML converter used for templates (headings, lists, tasks, quotes). */
export function markdownToHtml(md: string): string {
  const lines = md.replace(/\r\n/g, '\n').split('\n');
  const out: string[] = [];
  let list: 'ul' | 'ol' | 'task' | null = null;
  const close = () => {
    if (list) out.push(list === 'ol' ? '</ol>' : '</ul>');
    list = null;
  };
  const open = (kind: 'ul' | 'ol' | 'task') => {
    if (list === kind) return;
    close();
    out.push(kind === 'ol' ? '<ol>' : kind === 'task' ? '<ul data-type="taskList">' : '<ul>');
    list = kind;
  };
  for (const raw of lines) {
    const line = raw.trimEnd();
    let m: RegExpMatchArray | null;
    if ((m = line.match(/^(#{1,6})\s+(.*)$/))) {
      close();
      const lvl = Math.min(m[1].length, 3);
      out.push(`<h${lvl}>${inline(m[2])}</h${lvl}>`);
    } else if ((m = line.match(/^\s*[-*]\s+\[([ xX])\]\s?(.*)$/))) {
      open('task');
      out.push(`<li data-type="taskItem" data-checked="${m[1] !== ' '}"><p>${inline(m[2])}</p></li>`);
    } else if ((m = line.match(/^\s*[-*]\s+(.*)$/))) {
      open('ul');
      out.push(`<li><p>${inline(m[1])}</p></li>`);
    } else if ((m = line.match(/^\s*\d+[.)]\s+(.*)$/))) {
      open('ol');
      out.push(`<li><p>${inline(m[1])}</p></li>`);
    } else if ((m = line.match(/^>\s?(.*)$/))) {
      close();
      out.push(`<blockquote><p>${inline(m[1])}</p></blockquote>`);
    } else if (/^(-{3,}|\*{3,})$/.test(line)) {
      close();
      out.push('<hr>');
    } else if (line === '') {
      close();
    } else {
      close();
      out.push(`<p>${inline(line)}</p>`);
    }
  }
  close();
  return out.join('');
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
