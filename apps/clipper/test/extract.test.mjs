// Phase 9 acceptance (part 1): the article extractor handles 20 representative
// article-site HTML shapes and produces clean notes (no nav/footer boilerplate).
//
// Run with: node --test apps/clipper/test

import test from 'node:test';
import assert from 'node:assert/strict';

import { extractArticle, extractFullPage, extractSelection, extractBookmark, stripTags } from '../src/extract.js';

// 20 "sites": name + structural flavour. Each fixture embeds a unique article
// marker and boilerplate markers that must be stripped.
const SITES = [
  { name: 'news-a', wrap: 'article' },
  { name: 'news-b', wrap: 'main' },
  { name: 'blog-a', wrap: 'article' },
  { name: 'blog-b', wrap: 'main' },
  { name: 'magazine-a', wrap: 'article' },
  { name: 'magazine-b', wrap: 'main' },
  { name: 'docs-a', wrap: 'article' },
  { name: 'docs-b', wrap: 'main' },
  { name: 'forum-a', wrap: 'article' },
  { name: 'forum-b', wrap: 'main' },
  { name: 'recipe-a', wrap: 'article' },
  { name: 'recipe-b', wrap: 'main' },
  { name: 'travel-a', wrap: 'article' },
  { name: 'travel-b', wrap: 'main' },
  { name: 'tech-a', wrap: 'article' },
  { name: 'tech-b', wrap: 'main' },
  { name: 'sports-a', wrap: 'article' },
  { name: 'sports-b', wrap: 'main' },
  { name: 'culture-a', wrap: 'article' },
  { name: 'culture-b', wrap: 'main' },
];

function fixture(site) {
  const marker = `ARTICLE_MARKER_${site.name}`;
  const body = `
    <h1>${site.name} headline</h1>
    <p>${marker} The first paragraph explains the topic in detail.</p>
    <p>A second paragraph continues with more substance and context.</p>
    <ul><li>first point</li><li>second point</li></ul>
  `;
  const container =
    site.wrap === 'article'
      ? `<article class="post">${body}</article>`
      : `<main id="content">${body}</main>`;
  return `<!doctype html><html><head><title>${site.name} headline — Site</title></head>
    <body>
      <header>NAVIGATION_MARKER site chrome</header>
      <nav>HOME | WORLD | TECH</nav>
      ${container}
      <aside>RELATED_MARKER</aside>
      <footer>FOOTER_MARKER copyright</footer>
      <script>window.x = 1</script>
    </body></html>`;
}

for (const site of SITES) {
  test(`extracts clean article: ${site.name}`, () => {
    const html = fixture(site);
    const a = extractArticle(html);
    assert.ok(a.text.includes(`ARTICLE_MARKER_${site.name}`), 'article marker present');
    assert.ok(a.text.includes('first paragraph'), 'paragraph text present');
    assert.ok(!a.text.includes('NAVIGATION_MARKER'), 'nav stripped');
    assert.ok(!a.text.includes('FOOTER_MARKER'), 'footer stripped');
    assert.ok(!a.text.includes('RELATED_MARKER'), 'aside stripped');
    assert.ok(!a.text.includes('window.x'), 'script stripped');
    assert.ok(a.title.includes(site.name), 'title extracted');
    assert.ok(a.length > 40, 'non-trivial length');
  });
}

test('full page capture keeps content and strips scripts', () => {
  const html = fixture(SITES[0]);
  const full = extractFullPage(html);
  assert.ok(full.text.includes('ARTICLE_MARKER_news-a'));
  assert.ok(!full.text.includes('window.x'));
});

test('selection capture uses only the selection', () => {
  const sel = '<p>ONLY_SELECTION text</p>';
  const out = extractSelection('My selection', sel);
  assert.equal(out.text, 'ONLY_SELECTION text');
  assert.equal(out.title, 'My selection');
});

test('bookmark capture stores source URL and description', () => {
  const out = extractBookmark('Interesting', 'https://example.com/x', 'Worth reading');
  assert.ok(out.text.includes('https://example.com/x'));
  assert.ok(out.text.includes('Worth reading'));
});

test('stripTags decodes entities', () => {
  assert.equal(stripTags('<p>a &amp; b &lt;c&gt; &#39;d&#39;</p>'), "a & b <c> 'd'");
});
