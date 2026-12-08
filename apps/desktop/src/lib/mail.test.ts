import { describe, expect, it } from 'vitest';
import { buildMailto, normalizeLinkHref } from './mail';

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
