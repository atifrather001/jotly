//! Text helpers for merging note bodies (HTML from the editor).
//!
//! Bodies are compared as tokens, not characters: an HTML tag, an entity, a
//! word, a run of whitespace or a single other character. That keeps tags whole
//! when two edits meet, so merged HTML stays well formed in practice.

use similar::{capture_diff_slices, Algorithm, DiffOp};

/// Split HTML into merge tokens.
pub fn tokenize(s: &str) -> Vec<&str> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < s.len() {
        let start = i;
        let c = s[i..].chars().next().unwrap();
        if c == '<' {
            // A tag runs to the next '>' (or the end of the text).
            match s[i..].find('>') {
                Some(off) => i += off + 1,
                None => i = s.len(),
            }
        } else if c == '&' {
            // An entity such as &amp; or &#8212; (short, ends with ';').
            let rest = &s[i..];
            let end = rest
                .char_indices()
                .take(12)
                .find(|&(_, ch)| ch == ';' || ch == '<' || ch.is_whitespace());
            match end {
                Some((off, ';')) if off > 1 => i += off + 1,
                _ => i += 1,
            }
        } else if c.is_alphanumeric() {
            for ch in s[i..].chars() {
                if !ch.is_alphanumeric() {
                    break;
                }
                i += ch.len_utf8();
            }
        } else if c.is_whitespace() {
            for ch in s[i..].chars() {
                if !ch.is_whitespace() {
                    break;
                }
                i += ch.len_utf8();
            }
        } else {
            i += c.len_utf8();
        }
        debug_assert!(i > start && i <= b.len());
        out.push(&s[start..i]);
    }
    out
}

/// One change of `old` into `new`: delete `del` bytes at byte offset `at` of
/// the old text, then insert `ins` there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub at: usize,
    pub del: usize,
    pub ins: String,
}

/// Byte-offset edits that turn `old` into `new`, in ascending order.
pub fn edits(old: &str, new: &str) -> Vec<Edit> {
    if old == new {
        return Vec::new();
    }
    let a = tokenize(old);
    let b = tokenize(new);
    let mut offs = Vec::with_capacity(a.len() + 1);
    let mut o = 0;
    for t in &a {
        offs.push(o);
        o += t.len();
    }
    offs.push(o);
    let mut out: Vec<Edit> = Vec::new();
    for op in capture_diff_slices(Algorithm::Myers, &a, &b) {
        let (oi, ol, ni, nl) = match op {
            DiffOp::Equal { .. } => continue,
            DiffOp::Delete {
                old_index,
                old_len,
                new_index,
            } => (old_index, old_len, new_index, 0),
            DiffOp::Insert {
                old_index,
                new_index,
                new_len,
            } => (old_index, 0, new_index, new_len),
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => (old_index, old_len, new_index, new_len),
        };
        let at = offs[oi];
        let del = offs[oi + ol] - at;
        let ins: String = b[ni..ni + nl].concat();
        // Coalesce with the previous edit when they touch.
        if let Some(last) = out.last_mut() {
            if last.at + last.del == at {
                last.del += del;
                last.ins.push_str(&ins);
                continue;
            }
        }
        out.push(Edit { at, del, ins });
    }
    out
}

/// Apply edits (from [`edits`]) to `old`.
pub fn apply_edits(old: &str, edits: &[Edit]) -> String {
    let mut out = String::with_capacity(old.len());
    let mut pos = 0;
    for e in edits {
        out.push_str(&old[pos..e.at]);
        out.push_str(&e.ins);
        pos = e.at + e.del;
    }
    out.push_str(&old[pos..]);
    out
}

/// A change to the base: tokens `start..end` replaced by `repl`.
#[derive(Debug, Clone)]
struct Hunk<'a> {
    start: usize,
    end: usize,
    repl: Vec<&'a str>,
}

fn hunks<'a>(base: &[&'a str], other: &[&'a str]) -> Vec<Hunk<'a>> {
    let mut out: Vec<Hunk<'a>> = Vec::new();
    for op in capture_diff_slices(Algorithm::Myers, base, other) {
        let (oi, ol, ni, nl) = match op {
            DiffOp::Equal { .. } => continue,
            DiffOp::Delete {
                old_index,
                old_len,
                new_index,
            } => (old_index, old_len, new_index, 0),
            DiffOp::Insert {
                old_index,
                new_index,
                new_len,
            } => (old_index, 0, new_index, new_len),
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => (old_index, old_len, new_index, new_len),
        };
        let repl = other[ni..ni + nl].to_vec();
        if let Some(last) = out.last_mut() {
            if last.end == oi {
                last.end = oi + ol;
                last.repl.extend(repl);
                continue;
            }
        }
        out.push(Hunk {
            start: oi,
            end: oi + ol,
            repl,
        });
    }
    out
}

fn overlaps(h: &Hunk<'_>, lo: usize, hi: usize) -> bool {
    (h.start < hi && lo < h.end) || (h.start == h.end && lo == hi && h.start == lo)
}

/// Base tokens `lo..hi` with the given hunks (all inside that range) applied.
fn render<'a>(base: &[&'a str], lo: usize, hi: usize, hs: &[Hunk<'a>]) -> String {
    let mut out = String::new();
    let mut pos = lo;
    for h in hs {
        out.extend(base[pos..h.start].iter().copied());
        out.extend(h.repl.iter().copied());
        pos = h.end;
    }
    out.extend(base[pos..hi].iter().copied());
    out
}

/// Three-way merge: apply the changes from `base` to `ours` and from `base`
/// to `theirs` together. Changes in different places both apply. When both
/// sides changed the same place differently, both versions are kept (ours
/// first), so nothing typed on either side is lost.
pub fn merge3(base: &str, ours: &str, theirs: &str) -> String {
    if ours == theirs || theirs == base {
        return ours.to_string();
    }
    if ours == base {
        return theirs.to_string();
    }
    let b = tokenize(base);
    let ha = hunks(&b, &tokenize(ours));
    let hb = hunks(&b, &tokenize(theirs));
    let (mut i, mut j, mut pos) = (0usize, 0usize, 0usize);
    let mut out = String::with_capacity(ours.len().max(theirs.len()));
    loop {
        let next_a = ha.get(i).map(|h| h.start);
        let next_b = hb.get(j).map(|h| h.start);
        let (lo, hi) = match (next_a, next_b) {
            (None, None) => break,
            (Some(_), None) => (ha[i].start, ha[i].end),
            (None, Some(_)) => (hb[j].start, hb[j].end),
            (Some(x), Some(y)) => {
                if x <= y {
                    (ha[i].start, ha[i].end)
                } else {
                    (hb[j].start, hb[j].end)
                }
            }
        };
        let (mut lo, mut hi) = (lo, hi);
        let (ia, jb) = (i, j);
        loop {
            let mut grew = false;
            while i < ha.len() && overlaps(&ha[i], lo, hi) {
                lo = lo.min(ha[i].start);
                hi = hi.max(ha[i].end);
                i += 1;
                grew = true;
            }
            while j < hb.len() && overlaps(&hb[j], lo, hi) {
                lo = lo.min(hb[j].start);
                hi = hi.max(hb[j].end);
                j += 1;
                grew = true;
            }
            if !grew {
                break;
            }
        }
        out.extend(b[pos..lo].iter().copied());
        let a_side = &ha[ia..i];
        let b_side = &hb[jb..j];
        let va = render(&b, lo, hi, a_side);
        let vb = render(&b, lo, hi, b_side);
        if b_side.is_empty() {
            out.push_str(&va);
        } else if a_side.is_empty() || va == vb {
            out.push_str(&vb);
        } else if va.starts_with(vb.as_str()) || va.ends_with(vb.as_str()) {
            out.push_str(&va); // ours already contains their change
        } else if vb.starts_with(va.as_str()) || vb.ends_with(va.as_str()) {
            out.push_str(&vb);
        } else {
            out.push_str(&va);
            out.push_str(&vb);
        }
        pos = hi;
    }
    out.extend(b[pos..].iter().copied());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_keep_tags_whole() {
        let t = tokenize("<p>Hello <strong>wörld</strong> &amp; more</p>");
        assert_eq!(
            t,
            vec![
                "<p>",
                "Hello",
                " ",
                "<strong>",
                "wörld",
                "</strong>",
                " ",
                "&amp;",
                " ",
                "more",
                "</p>"
            ]
        );
        assert_eq!(t.concat(), "<p>Hello <strong>wörld</strong> &amp; more</p>");
    }

    #[test]
    fn edits_round_trip() {
        let cases = [
            ("", "<p>new</p>"),
            ("<p>a b c</p>", "<p>a c d</p>"),
            ("<p>one</p><p>two</p>", "<p>two</p>"),
            ("<p>héllo 😀</p>", "<p>héllo there 😀!</p>"),
            ("<p>x</p>", ""),
        ];
        for (a, b) in cases {
            assert_eq!(apply_edits(a, &edits(a, b)), b, "{a} -> {b}");
        }
    }

    #[test]
    fn merge_different_places() {
        let base = "<p>Shopping list</p><p>milk</p><p>bread</p>";
        let ours = "<p>Shopping list</p><p>milk</p><p>eggs</p><p>bread</p>";
        let theirs = "<p>Shopping list for Saturday</p><p>milk</p><p>bread</p>";
        assert_eq!(
            merge3(base, ours, theirs),
            "<p>Shopping list for Saturday</p><p>milk</p><p>eggs</p><p>bread</p>"
        );
    }

    #[test]
    fn merge_same_place_keeps_both() {
        let base = "<p>Meeting at</p>";
        let ours = "<p>Meeting at noon</p>";
        let theirs = "<p>Meeting at 3pm</p>";
        let m = merge3(base, ours, theirs);
        assert!(m.contains("noon") && m.contains("3pm"), "{m}");
    }

    #[test]
    fn merge_identical_change_once() {
        let base = "<p>a</p>";
        let both = "<p>a b</p>";
        assert_eq!(merge3(base, both, both), both);
        assert_eq!(
            merge3(base, "<p>a b</p><p>c</p>", "<p>a b</p>"),
            "<p>a b</p><p>c</p>"
        );
    }

    #[test]
    fn merge_delete_vs_edit_elsewhere() {
        let base = "<p>one</p><p>two</p><p>three</p>";
        let ours = "<p>one</p><p>three</p>";
        let theirs = "<p>one</p><p>two</p><p>three and four</p>";
        assert_eq!(
            merge3(base, ours, theirs),
            "<p>one</p><p>three and four</p>"
        );
    }
}
