//! Price-free BoQ row table as a grayscale PNG (No | Qty | Product # | Description).

use super::font;
use crate::detect::Item;
use std::io::Write;

/// 4 px per font dot: crisp when Excel scales it down and when printed.
pub(super) const SCALE: usize = 4;
const ADV: usize = (font::W + 1) * SCALE; // px per char
const PAD: usize = 3 * SCALE;
/// Baseline-to-baseline step of wrapped Description lines.
const LINE: usize = (font::H + 2) * SCALE;
/// Description never wraps narrower than this (header "Description" stays on one line).
const MIN_DESC: usize = 12;
const HEAD: [&str; 4] = ["No", "Qty", "Product #", "Description"];
/// Max chars per column; longer text ends in `…`.
const MAX: [usize; 4] = [6, 7, 24, 60];
const WHITE: u8 = 255;
const HEAD_BG: u8 = 220;
const INK: u8 = 0;
const LINE_INK: u8 = 128;

/// One-line, length-capped cell text.
fn cell(s: &str, max: usize) -> Vec<char> {
    let mut c: Vec<char> = s
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .collect();
    if c.len() > max {
        c.truncate(max - 1);
        c.push('\u{2026}');
    }
    c
}

/// Word-wrap into lines of at most `n` chars; longer words are split.
fn wrap(s: &[char], n: usize) -> Vec<Vec<char>> {
    let (mut lines, mut cur) = (Vec::new(), Vec::<char>::new());
    for word in s.split(|&c| c == ' ') {
        for piece in word.chunks(n) {
            if !cur.is_empty() && cur.len() + 1 + piece.len() > n {
                lines.push(std::mem::take(&mut cur));
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.extend(piece);
        }
    }
    if !cur.is_empty() || lines.is_empty() {
        lines.push(cur);
    }
    lines
}

/// Render `(BoQ number, item)` rows. Description wraps so the PNG is at most `max_w` px wide
/// when the fixed columns leave room. PNG bytes are deterministic for the same input.
pub fn render(rows: &[(u32, &Item)], max_w: usize) -> Vec<u8> {
    let mut table = vec![HEAD.map(|h| h.chars().collect::<Vec<_>>())];
    for (no, it) in rows {
        let t = [
            no.to_string(),
            it.qty.to_string(),
            it.part_no.clone(),
            it.description.clone(),
        ];
        table.push(std::array::from_fn(|i| cell(&t[i], MAX[i])));
    }
    let chars: [usize; 4] =
        std::array::from_fn(|i| table.iter().map(|r| r[i].len()).max().unwrap_or(0));
    let mut col_w = chars.map(|n| n * ADV + 2 * PAD);
    let fixed = col_w[..3].iter().sum::<usize>() + 4 * PAD + 1;
    let desc = chars[3]
        .min((max_w.saturating_sub(fixed) / ADV).max(MIN_DESC))
        .max(1);
    col_w[3] = desc * ADV + 4 * PAD; // Description: keep the last glyph off the border
    let wrapped: Vec<_> = table.iter().map(|r| wrap(&r[3], desc)).collect();
    let row_h = |lines: usize| 2 * PAD + font::H * SCALE + (lines - 1) * LINE;
    let w = col_w.iter().sum::<usize>() + 1;
    let h = wrapped.iter().map(|l| row_h(l.len())).sum::<usize>() + 1;
    let mut px = vec![WHITE; w * h];

    let mut y0 = 0;
    for (r, (row, desc)) in table.iter().zip(&wrapped).enumerate() {
        let rh = row_h(desc.len());
        if r == 0 {
            px[..rh * w].fill(HEAD_BG);
        }
        px[y0 * w..(y0 + 1) * w].fill(LINE_INK);
        let mut x0 = 0;
        for (c, text) in row.iter().enumerate() {
            let lines = if c == 3 {
                desc.as_slice()
            } else {
                std::slice::from_ref(text)
            };
            for (l, line) in lines.iter().enumerate() {
                for (k, &ch) in line.iter().enumerate() {
                    draw(&mut px, w, x0 + PAD + k * ADV, y0 + PAD + l * LINE, ch);
                }
            }
            x0 += col_w[c];
        }
        y0 += rh;
    }
    px[(h - 1) * w..].fill(LINE_INK);
    let mut x = 0;
    for cw in std::iter::once(0).chain(col_w) {
        x += cw;
        let x = x.min(w - 1);
        for y in 0..h {
            px[y * w + x] = LINE_INK;
        }
    }
    encode(&px, w, h)
}

fn draw(px: &mut [u8], w: usize, x0: usize, y0: usize, ch: char) {
    for (cx, col) in font::glyph(ch).iter().enumerate() {
        for cy in 0..font::H {
            if col >> cy & 1 == 1 {
                for dy in 0..SCALE {
                    let at = (y0 + cy * SCALE + dy) * w + x0 + cx * SCALE;
                    px[at..at + SCALE].fill(INK);
                }
            }
        }
    }
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend(kind);
    out.extend(data);
    let crc = crc32fast::hash(&out[start..]);
    out.extend(crc.to_be_bytes());
}

/// 8-bit grayscale PNG, filter 0 on every scanline.
fn encode(px: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut raw = Vec::with_capacity((w + 1) * h);
    for line in px.chunks(w) {
        raw.push(0);
        raw.extend(line);
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(&raw).expect("write to Vec");
    let idat = z.finish().expect("write to Vec");

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend((w as u32).to_be_bytes());
    ihdr.extend((h as u32).to_be_bytes());
    ihdr.extend([8, 0, 0, 0, 0]); // depth 8, grayscale, deflate, filter 0, no interlace

    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &idat);
    chunk(&mut out, b"IEND", &[]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::{Confidence, Source};
    use std::io::Read;

    fn item(part: &str, desc: &str) -> Item {
        Item {
            part_no: part.into(),
            qty: 3,
            description: desc.into(),
            group_label: None,
            source: Source {
                file: "t.xlsx".into(),
                sheet: None,
                page: None,
                row: 1,
            },
            confidence: Confidence::High,
            reasons: vec![],
        }
    }

    fn dims(png: &[u8]) -> (u32, u32) {
        let be = |i: usize| u32::from_be_bytes(png[i..i + 4].try_into().unwrap());
        (be(16), be(20))
    }

    #[test]
    fn signature_ihdr_and_idat_size() {
        let a = item("P19720-B21", "HPE DL380 Gen11 — ünïcode server");
        let png = render(&[(1, &a)], usize::MAX);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[8..16], b"\0\0\0\x0dIHDR");
        assert_eq!(&png[24..29], [8, 0, 0, 0, 0]);
        assert_eq!(crc32fast::hash(&png[12..29]).to_be_bytes(), png[29..33]);
        assert!(png.ends_with(b"\0\0\0\0IEND\xae\x42\x60\x82"));
        let (w, h) = dims(&png);
        let len = u32::from_be_bytes(png[33..37].try_into().unwrap()) as usize;
        assert_eq!(&png[37..41], b"IDAT");
        let mut raw = Vec::new();
        flate2::read::ZlibDecoder::new(&png[41..41 + len])
            .read_to_end(&mut raw)
            .unwrap();
        assert_eq!(raw.len(), (w as usize + 1) * h as usize);
    }

    #[test]
    fn grows_with_rows_and_text() {
        let a = item("P1", "short");
        let b = item("P2-LONGER-PART", &"long description ".repeat(20));
        let (w1, h1) = dims(&render(&[(1, &a)], usize::MAX));
        let (w2, h2) = dims(&render(&[(1, &a), (2, &b)], usize::MAX));
        let (_, h3) = dims(&render(&[(1, &a), (2, &b), (3, &a)], usize::MAX));
        assert!(w2 > w1 && h2 > h1 && h3 > h2);
        // description capped: far shorter than 340 chars would need
        assert!((w2 as usize) < 120 * ADV);
    }

    #[test]
    fn wraps_description_to_width() {
        let a = item("P1", &"word ".repeat(12));
        let (w1, h1) = dims(&render(&[(1, &a)], usize::MAX));
        let (w2, h2) = dims(&render(&[(1, &a)], 900));
        assert!(w2 <= 900 && w2 < w1 && h2 > h1, "{w1}x{h1} -> {w2}x{h2}");
        let text = |n| {
            wrap(&"ab cdefgh ij".chars().collect::<Vec<_>>(), n)
                .iter()
                .map(|l| l.iter().collect::<String>())
                .collect::<Vec<_>>()
        };
        assert_eq!(text(5), ["ab", "cdefg", "h ij"]);
        assert_eq!(text(20), ["ab cdefgh ij"]);
    }

    #[test]
    fn deterministic() {
        let a = item("P1", "x");
        assert_eq!(render(&[(7, &a)], 300), render(&[(7, &a)], 300));
    }

    #[test]
    fn truncates_with_ellipsis_and_flattens_whitespace() {
        assert_eq!(cell("a\n b", 10).iter().collect::<String>(), "a b");
        assert_eq!(cell("abcdef", 4).iter().collect::<String>(), "abc\u{2026}");
        assert_eq!(font::glyph('é'), font::glyph('?'));
        assert_ne!(font::glyph('\u{2026}'), font::glyph('?'));
    }
}
