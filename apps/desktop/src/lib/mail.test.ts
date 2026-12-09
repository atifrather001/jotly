import { describe, expect, it } from 'vitest';
import { buildComposeUrl, buildMailto, normalizeLinkHref, parseRecipients } from './mail';

describe('buildMailto', () => {
  it('encodes subject and body with CRLF line breaks', () => {
    const { url, truncated } = buildMailto('Shopping & stuff', 'Eggs\nMilk');
    expect(truncated).toBe(false);
    expect(url).toBe('mailto:?subject=Shopping%20%26%20stuff&body=Eggs%0D%0AMilk');
  });

  it('uses a default subject for untitled notes', () => {
    expect(buildMailto('  ', 'x').url).toContain('subject=Note%20from%20Jotly');
  });

  it('shortens long bodies to fit the limit', () => {
    const body = 'word '.repeat(2000);
    const { url, truncated } = buildMailto('Long', body, 1900);
    expect(truncated).toBe(true);
    expect(url.length).toBeLessThanOrEqual(1900);
    expect(decodeURIComponent(url)).toContain('full text is on your clipboard');
  });

  it('never splits emoji when shortening', () => {
    const { url } = buildMailto('E', '😀'.repeat(1000), 600);
    expect(() => decodeURIComponent(url)).not.toThrow();
  });
});

describe('normalizeLinkHref', () => {
  it('keeps web and mail links', () => {
    expect(normalizeLinkHref('https://a.com/x')).toBe('https://a.com/x');
    expect(normalizeLinkHref('mailto:a@b.com')).toBe('mailto:a@b.com');
  });
  it('adds a scheme where it is missing', () => {
    expect(normalizeLinkHref('www.example.com')).toBe('https://www.example.com');
    expect(normalizeLinkHref('a@b.com')).toBe('mailto:a@b.com');
  });
  it('refuses other schemes', () => {
    expect(normalizeLinkHref('javascript:alert(1)')).toBeNull();
    expect(normalizeLinkHref('file:///etc/passwd')).toBeNull();
    expect(normalizeLinkHref('#anchor')).toBeNull();
  });
});

describe('buildComposeUrl', () => {
  it('puts recipients in a mailto link', () => {
    const { url } = buildComposeUrl('default', ['a@b.com', 'c@d.org'], 'Hi', 'x');
    expect(url).toBe('mailto:a@b.com,c@d.org?subject=Hi&body=x');
  });
  it('builds Gmail and Outlook compose links', () => {
    expect(buildComposeUrl('gmail', ['a@b.com'], 'Hi there', 'x').url).toBe(
      'https://mail.google.com/mail/?view=cm&fs=1&to=a%40b.com&su=Hi%20there&body=x',
    );
    expect(buildComposeUrl('outlook', [], 'Hi', 'x').url).toBe(
      'https://outlook.live.com/mail/0/deeplink/compose?to=&subject=Hi&body=x',
    );
  });
  it('allows longer bodies for webmail', () => {
    const body = 'a'.repeat(5000);
    expect(buildComposeUrl('default', [], 'S', body).truncated).toBe(true);
    expect(buildComposeUrl('gmail', [], 'S', body).truncated).toBe(false);
  });
});

describe('parseRecipients', () => {
  it('splits on commas, semicolons and spaces', () => {
    expect(parseRecipients('a@b.com, c@d.org;e@f.io')).toEqual(['a@b.com', 'c@d.org', 'e@f.io']);
    expect(parseRecipients('  ')).toEqual([]);
  });
  it('rejects things that are not addresses', () => {
    expect(parseRecipients('bob')).toBeNull();
    expect(parseRecipients('a@b.com, nope')).toBeNull();
  });
});
