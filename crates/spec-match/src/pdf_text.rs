//! PDF pages to text lines split into column cells. Uses pdf-extract (same crate as boq-core).

use std::path::Path;

/// One page: `None` when the page has no text layer or could not be decoded.
pub(crate) type Page = Option<Vec<Vec<String>>>;

struct Glyph {
    x: f64,
    y: f64,
    w: f64,
    size: f64,
    ch: String,
}

#[derive(Default)]
struct Collector {
    flip: pdf_extract::Transform,
    glyphs: Vec<Glyph>,
}

impl pdf_extract::OutputDev for Collector {
    fn begin_page(
        &mut self,
        _: u32,
        mb: &pdf_extract::MediaBox,
        _: Option<(f64, f64, f64, f64)>,
    ) -> Result<(), pdf_extract::OutputError> {
        self.flip = pdf_extract::Transform::row_major(1., 0., 0., -1., 0., mb.ury - mb.lly);
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), pdf_extract::OutputError> {
        Ok(())
    }
    fn output_character(
        &mut self,
        trm: &pdf_extract::Transform,
        width: f64,
        _: f64,
        font_size: f64,
        ch: &str,
    ) -> Result<(), pdf_extract::OutputError> {
        let pos = trm.post_transform(&self.flip);
        let (vx, vy) = (
            font_size * (trm.m11 + trm.m21),
            font_size * (trm.m12 + trm.m22),
        );
        let size = (vx * vy).abs().sqrt();
        if size > 0.0 && !ch.trim().is_empty() {
            self.glyphs.push(Glyph {
                x: pos.m31,
                y: pos.m32,
                w: width * size,
                size,
                ch: ch.to_string(),
            });
        }
        Ok(())
    }
    fn begin_word(&mut self) -> Result<(), pdf_extract::OutputError> {
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), pdf_extract::OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), pdf_extract::OutputError> {
        Ok(())
    }
}

/// All pages of `path`, top to bottom. Err = the file itself cannot be opened (bad PDF, password).
pub(crate) fn pages(path: &Path) -> Result<Vec<Page>, String> {
    let mut doc =
        pdf_extract::Document::load(path).map_err(|e| format!("cannot parse PDF: {e}"))?;
    // vendor PDFs often carry an owner password only; an empty user password opens them
    if doc.is_encrypted() && doc.decrypt("").is_err() {
        return Err("password-protected PDF: not supported".into());
    }
    let nums: Vec<u32> = doc.get_pages().keys().copied().collect();
    Ok(nums
        .into_iter()
        .map(|n| {
            let mut col = Collector::default();
            // pdf-extract panics on some malformed fonts or pages: that page is unreadable, the file is not
            let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                pdf_extract::output_doc_page(&doc, &mut col, n)
            }));
            match ok {
                Ok(Ok(())) if !col.glyphs.is_empty() => Some(lines(col.glyphs)),
                _ => None,
            }
        })
        .collect())
}

/// Glyphs to lines (same baseline) to cells (split on gaps wider than 1 em). Words join on 0.15 em gaps.
fn lines(mut g: Vec<Glyph>) -> Vec<Vec<String>> {
    g.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut rows: Vec<Vec<Glyph>> = Vec::new();
    for c in g {
        match rows.last_mut() {
            Some(r) if (c.y - r[0].y).abs() <= r[0].size * 0.4 => r.push(c),
            _ => rows.push(vec![c]),
        }
    }
    rows.into_iter()
        .map(|mut r| {
            r.sort_by(|a, b| a.x.total_cmp(&b.x));
            r.dedup_by(|b, a| a.ch == b.ch && (a.x - b.x).abs() < 0.1); // fake-bold double strikes
            let mut cells: Vec<String> = Vec::new();
            let mut end = f64::MIN;
            for c in &r {
                let gap = c.x - end;
                match cells.last_mut() {
                    Some(cell) if gap <= c.size => {
                        if gap > c.size * 0.15 {
                            cell.push(' ');
                        }
                        cell.push_str(&c.ch);
                    }
                    _ => cells.push(c.ch.clone()),
                }
                end = c.x + c.w;
            }
            cells
        })
        .collect()
}
