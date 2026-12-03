// Article extraction for the Jotly web clipper.
//
// Self-contained, dependency-free, and DOM-optional: it accepts an HTML string
// (the page's outerHTML) and returns a simplified article. This keeps the
// extension buildless and lets the same code run under `node --test`.

const BOILERPLATE_TAGS = ['script', 'style', 'noscript', 'nav', 'header', 'footer', 'aside', 'form', 'svg', 'iframe', 'template'];

/** Decode a small set of common HTML entities. */
export function decodeEntities(s) {
  return s
    .replace(/&nbsp;/gi, ' ')
    .replace(/&amp;/gi, '&')
    .replace(/&lt;/gi, '<')
    .replace(/&gt;/gi, '>')
    .replace(/&quot;/gi, '"')
    .replace(/&#39;|&apos;/gi, "'")
    .replace(/&#x27;/gi, "'")
    .replace(/&#(\d+);/g, (_, n) => String.fromCharCode(Number(n)));
}

/** Strip all tags from a fragment and collapse whitespace. */
export function stripTags(html) {
  return decodeEntities(String(html).replace(/<[^>]*>/g, ' '))
    .replace(/\s+/g, ' ')
    .trim();
}

/** Remove boilerplate elements (script/nav/footer/...). */
export function removeBoilerplate(html) {
  let out = String(html);
  for (const tag of BOILERPLATE_TAGS) {
    const re = new RegExp(`<${tag}\\b[^>]*>[\\s\\S]*?<\\/${tag}>`, 'gi');
    out = out.replace(re, '');
  }
  return out;
}

/** Extract the page title. */
export function getTitle(html) {
  const titleTag = /<title[^>]*>([\s\S]*?)<\/title>/i.exec(html);
  const h1 = /<h1[^>]*>([\s\S]*?)<\/h1>/i.exec(html);
  const og = /<meta[^>]+property=["']og:title["'][^>]+content=["']([^"']+)["']/i.exec(html);
  const candidates = [og && og[1], h1 && h1[1], titleTag && titleTag[1]];
  for (const c of candidates) {
    if (c) {
      const t = stripTags(c);
      if (t) return t;
    }
  }
  return 'Untitled';
}

/** Return the body of the largest <article> or <main>, else the body. */
export function pickContainer(html) {
  const articles = [...String(html).matchAll(/<article\b[^>]*>([\s\S]*?)<\/article>/gi)].map((m) => m[1]);
  if (articles.length) {
    return articles.sort((a, b) => stripTags(b).length - stripTags(a).length)[0];
  }
  const main = /<main\b[^>]*>([\s\S]*?)<\/main>/i.exec(html);
  if (main) return main[1];
  const body = /<body\b[^>]*>([\s\S]*?)<\/body>/i.exec(html);
  return body ? body[1] : html;
}

/**
 * Keep readable blocks (paragraphs, headings, list items, quotes, code) and
 * drop the rest of the markup.
 */
export function simplify(html) {
  const kept = [];
  const re = /<(p|h[1-6]|li|blockquote|pre)\b[^>]*>([\s\S]*?)<\/\1>/gi;
  let m;
  while ((m = re.exec(html)) !== null) {
    const tag = m[1].toLowerCase();
    const text = stripTags(m[2]);
    if (!text) continue;
    if (tag.startsWith('h')) {
      kept.push(`\n\n## ${text}\n`);
    } else if (tag === 'li') {
      kept.push(`- ${text}`);
    } else if (tag === 'blockquote') {
      kept.push(`> ${text}`);
    } else if (tag === 'pre') {
      kept.push('```\n' + text + '\n```');
    } else {
      kept.push(text);
    }
  }
  return kept.join('\n\n').replace(/\n{3,}/g, '\n\n').trim();
}

/**
 * Extract an article from a page's HTML.
 * @returns {{title: string, text: string, html: string, length: number}}
 */
export function extractArticle(html) {
  const cleaned = removeBoilerplate(html);
  const title = getTitle(cleaned) || getTitle(html);
  const container = pickContainer(cleaned);
  const text = simplify(container);
  return { title, text, html: container, length: text.length };
}

/** Full-page capture: everything visible, tags stripped. */
export function extractFullPage(html) {
  const cleaned = removeBoilerplate(html);
  return { title: getTitle(html), text: simplify(cleaned), html: cleaned, length: stripTags(cleaned).length };
}

/** Selection capture: just the selected HTML. */
export function extractSelection(title, selectedHtml) {
  return { title, text: simplify(selectedHtml), html: selectedHtml, length: stripTags(selectedHtml).length };
}

/** Bookmark: title + URL + description only. */
export function extractBookmark(title, url, description) {
  const text = [`Source: ${url}`, description || ''].filter(Boolean).join('\n\n');
  return { title, text, html: '', length: text.length };
}
