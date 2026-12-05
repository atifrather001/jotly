// Markdown → editor HTML (CommonMark/GFM subset) and #hashtag helpers.
import { escapeHtml } from './html';

function inline(s: string): string {
  // Protect inline code first so its contents are not formatted.
  const codes: string[] = [];
  let t = s.replace(/`([^`]+)`/g, (_m, c) => {
    codes.push(c);
    return `\u0000${codes.length - 1}\u0000`;
  });
  t = escapeHtml(t)
    .replace(/!\[([^\]]*)\]\(((?:https?:|data:image\/)[^)\s]+)\)/g, '<img src="$2" alt="$1">')
    .replace(/\[([^\]]+)\]\(((?:https?:|mailto:)[^)\s]+)\)/g, '<a href="$2">$1</a>')
    .replace(/(^|[\s(])(https?:\/\/[^\s<)]+)/g, '$1<a href="$2">$2</a>')
    .replace(/\*\*\*(.+?)\*\*\*/g, '<strong><em>$1</em></strong>')
    .replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>')
    .replace(/(^|[^\w])__(.+?)__(?=[^\w]|$)/g, '$1<strong>$2</strong>')
    .replace(/(^|[^\w*])\*(?!\s)(.+?)\*(?=[^\w*]|$)/g, '$1<em>$2</em>')
    .replace(/(^|[^\w])_(?!\s)(.+?)_(?=[^\w]|$)/g, '$1<em>$2</em>')
    .replace(/~~(.+?)~~/g, '<s>$1</s>')
    .replace(/==(.+?)==/g, '<mark>$1</mark>');
  // eslint-disable-next-line no-control-regex -- NUL bytes are our own placeholder markers for inline code
  return t.replace(/\u0000(\d+)\u0000/g, (_m, i) => `<code>${escapeHtml(codes[Number(i)])}</code>`);
}

const isTableSep = (l: string) => /^\s*\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)*\|?\s*$/.test(l);
const splitRow = (l: string) => l.trim().replace(/^\|/, '').replace(/\|$/, '').split('|').map((c) => c.trim());

/** Convert Markdown to the HTML the editor understands. */
export function markdownToHtml(md: string): string {
  const lines = md.replace(/\r\n?/g, '\n').split('\n');
  const out: string[] = [];
  let list: 'ul' | 'ol' | 'task' | null = null;
  let para: string[] = [];
  const flushPara = () => {
    if (para.length) out.push(`<p>${para.map(inline).join('<br>')}</p>`);
    para = [];
  };
  const closeList = () => {
    if (list) out.push(list === 'ol' ? '</ol>' : '</ul>');
    list = null;
  };
  const openList = (kind: 'ul' | 'ol' | 'task', start?: number) => {
    if (list === kind) return;
    closeList();
    out.push(kind === 'ol' ? (start && start !== 1 ? `<ol start="${start}">` : '<ol>') : kind === 'task' ? '<ul data-type="taskList">' : '<ul>');
    list = kind;
  };
  const closeAll = () => {
    flushPara();
    closeList();
  };

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i].replace(/\s+$/, '');
    let m: RegExpMatchArray | null;

    // fenced code block
    if ((m = line.match(/^\s*(```|~~~)\s*([\w+-]*)/))) {
      closeAll();
      const fence = m[1];
      const lang = m[2];
      const body: string[] = [];
      i++;
      while (i < lines.length && !lines[i].trim().startsWith(fence)) body.push(lines[i++]);
      out.push(`<pre><code${lang ? ` class="language-${escapeHtml(lang)}"` : ''}>${escapeHtml(body.join('\n'))}</code></pre>`);
      continue;
    }
    // GFM table
    if (line.includes('|') && i + 1 < lines.length && isTableSep(lines[i + 1])) {
      closeAll();
      const head = splitRow(line);
      i += 2;
      const rows: string[][] = [];
      while (i < lines.length && lines[i].includes('|') && lines[i].trim()) rows.push(splitRow(lines[i++]));
      i--;
      out.push(
        '<table><tbody><tr>' + head.map((c) => `<th><p>${inline(c)}</p></th>`).join('') + '</tr>' +
          rows.map((r) => '<tr>' + head.map((_, k) => `<td><p>${inline(r[k] ?? '')}</p></td>`).join('') + '</tr>').join('') +
          '</tbody></table>',
      );
      continue;
    }
    if ((m = line.match(/^(#{1,6})\s+(.*?)\s*#*$/))) {
      closeAll();
      const lvl = Math.min(m[1].length, 3);
      out.push(`<h${lvl}>${inline(m[2])}</h${lvl}>`);
    } else if ((m = line.match(/^\s*[-*+]\s+\[([ xX])\]\s?(.*)$/))) {
      flushPara();
      openList('task');
      out.push(`<li data-type="taskItem" data-checked="${m[1] !== ' '}"><p>${inline(m[2])}</p></li>`);
    } else if ((m = line.match(/^\s*[-*+]\s+(.*)$/)) && !/^(\s*[-*]){3,}$/.test(line)) {
      flushPara();
      openList('ul');
      out.push(`<li><p>${inline(m[1])}</p></li>`);
    } else if ((m = line.match(/^\s*(\d+)[.)]\s+(.*)$/))) {
      flushPara();
      openList('ol', Number(m[1]));
      out.push(`<li><p>${inline(m[2])}</p></li>`);
    } else if ((m = line.match(/^\s*>\s?(.*)$/))) {
      closeAll();
      const quote = [m[1]];
      while (i + 1 < lines.length && /^\s*>/.test(lines[i + 1])) quote.push(lines[++i].replace(/^\s*>\s?/, ''));
      out.push(`<blockquote>${markdownToHtml(quote.join('\n'))}</blockquote>`);
    } else if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(line)) {
      closeAll();
      out.push('<hr>');
    } else if (line.trim() === '') {
      closeAll();
    } else {
      closeList();
      para.push(line.trim());
    }
  }
  closeAll();
  return out.join('');
}

/** Heuristic: does pasted plain text look like Markdown worth converting? */
export function looksLikeMarkdown(text: string): boolean {
  const lines = text.split(/\r?\n/);
  let score = 0;
  for (const l of lines) {
    if (/^#{1,6}\s+\S/.test(l)) score += 2;
    else if (/^\s*[-*+]\s+\[[ xX]\]\s/.test(l)) score += 2;
    else if (/^\s*[-*+]\s+\S/.test(l) || /^\s*\d+[.)]\s+\S/.test(l)) score += 1;
    else if (/^\s*(```|~~~)/.test(l)) score += 2;
    else if (/^\s*>\s/.test(l)) score += 1;
    else if (/^\s*\|.*\|\s*$/.test(l)) score += 1;
    if (/\*\*[^*]+\*\*|\[[^\]]+\]\(https?:[^)]+\)|`[^`]+`/.test(l)) score += 1;
  }
  return score >= 2;
}

export interface ParsedMarkdownFile {
  title: string;
  html: string;
  text: string;
  tags: string[];
}

/** Parse a .md file: YAML front matter (title, tags), first H1 as title, else the file name. */
export function parseMarkdownFile(source: string, fileName: string): ParsedMarkdownFile {
  let md = source.replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n');
  let title = '';
  const tags: string[] = [];
  const fm = md.match(/^---\n([\s\S]*?)\n---\n?/);
  if (fm) {
    md = md.slice(fm[0].length);
    const y = fm[1];
    const t = y.match(/^title:\s*["']?(.+?)["']?\s*$/m);
    if (t) title = t[1];
    const inlineTags = y.match(/^tags:\s*\[(.*)\]\s*$/m);
    if (inlineTags) tags.push(...inlineTags[1].split(',').map((s) => s.trim().replace(/^["'#]|["']$/g, '')).filter(Boolean));
    else {
      const block = y.match(/^tags:\s*\n((?:\s*-\s*.+\n?)+)/m);
      if (block) tags.push(...block[1].split('\n').map((s) => s.replace(/^\s*-\s*/, '').trim().replace(/^["'#]|["']$/g, '')).filter(Boolean));
      const single = y.match(/^tags:\s*([^\n[]+)$/m);
      if (!block && single) tags.push(...single[1].split(/[,\s]+/).map((s) => s.replace(/^#/, '')).filter(Boolean));
    }
  }
  if (!title) {
    const h1 = md.match(/^\s*#\s+(.+?)\s*#*\s*$/m);
    if (h1 && md.trimStart().startsWith(h1[0].trimStart())) {
      title = h1[1];
      md = md.replace(h1[0], '').replace(/^\n+/, '');
    }
  }
  if (!title) title = fileName.replace(/\.(md|markdown|mdown|txt)$/i, '').trim() || 'Untitled';
  const html = markdownToHtml(md);
  for (const t of extractHashtags(md, true)) if (!tags.some((x) => x.toLowerCase() === t.toLowerCase())) tags.push(t);
  return { title, html, text: md, tags };
}

// ── #hashtags ──
// A hashtag starts at the beginning of a line or after whitespace/punctuation,
// contains letters/digits/_/-/ (nested like #work/projects), and must include a letter.
const HASHTAG_RE = /(^|[\s([{,;])#([\p{L}\p{N}_](?:[\p{L}\p{N}_\-/]*[\p{L}\p{N}_])?)(?=$|[\s)\]},;:.!?])/gu;

/**
 * Hashtags in plain text. With `complete = false`, a tag at the very end of a
 * line or of the text is skipped (it may still be being typed).
 */
export function extractHashtags(text: string, complete: boolean): string[] {
  const seen = new Map<string, string>();
  // Ignore fenced code and inline code
  const clean = text.replace(/```[\s\S]*?```/g, ' ').replace(/`[^`\n]*`/g, ' ');
  for (const m of clean.matchAll(HASHTAG_RE)) {
    const name = m[2];
    if (!/\p{L}/u.test(name) || name.length > 64) continue;
    const end = (m.index ?? 0) + m[0].length;
    if (!complete) {
      const next = clean[end];
      if (next === undefined || next === '\n') continue;
    }
    const key = name.toLowerCase();
    if (!seen.has(key)) seen.set(key, name);
  }
  return [...seen.values()];
}

export { HASHTAG_RE };

/** True when `#name` would be read back as this exact tag (no spaces etc.). */
export function isHashtagName(name: string): boolean {
  if (!name || name.length > 64 || !/\p{L}/u.test(name)) return false;
  const found = extractHashtags(` #${name} `, true);
  return found.length === 1 && found[0] === name;
}

/**
 * Where #words turn into tags:
 * - 'firstLine' (default): only in the first line under the title, so a # in
 *   the rest of the note stays plain text / Markdown.
 * - 'anywhere': anywhere in the note (outside code).
 * - 'off': never.
 */
export type HashtagMode = 'firstLine' | 'anywhere' | 'off';
const HASHTAG_MODE_KEY = 'jotly-hashtag-mode';
export function getHashtagMode(): HashtagMode {
  try {
    const v = localStorage.getItem(HASHTAG_MODE_KEY);
    if (v === 'anywhere' || v === 'off' || v === 'firstLine') return v;
  } catch { /* no storage */ }
  return 'firstLine';
}
export function setHashtagMode(mode: HashtagMode) {
  try { localStorage.setItem(HASHTAG_MODE_KEY, mode); } catch { /* no storage */ }
}

/** Text of the note's first block when it is a paragraph (the "tag line"). */
export function tagLineText(html: string): string {
  if (!html) return '';
  const doc = new DOMParser().parseFromString(html, 'text/html');
  const first = doc.body.firstElementChild;
  if (!first || first.tagName !== 'P') return '';
  // When the writer has moved on to a later line, the last tag is finished.
  return (first.textContent ?? '') + (first.nextElementSibling ? ' ' : '');
}

/** The text hashtags are read from for the current mode ('' when off). */
export function hashtagSource(html: string, text: string, mode: HashtagMode = getHashtagMode()): string {
  if (mode === 'off') return '';
  if (mode === 'firstLine') return tagLineText(html);
  return text;
}
