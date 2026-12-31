//! Text lines to SKU rows, and the platform name from a title page. Shape rules only, no page layout.

use crate::index::{Attr, Row};
use crate::parse::{Parsed, parse_line};
use boq_core::detect::split_pn;

/// A row = a line with a cell that is wholly an HPE part number plus a text cell beside it.
/// SKU in the first cell: description follows; otherwise description precedes the SKU.
pub(crate) fn rows_in(cells: &[String], file: &str, page: u32, platform: &str, out: &mut Vec<Row>) {
    // ponytail: a description wrapped onto a 2nd line keeps only its 1st line; join wraps if matching needs them
    let skus: Vec<(usize, String)> = cells
        .iter()
        .enumerate()
        .filter_map(|(i, c)| sku(c).map(|s| (i, s)))
        .collect();
    let sku_first = skus.first().is_some_and(|&(i, _)| i == 0);
    for (k, (i, s)) in skus.iter().enumerate() {
        let span = if sku_first {
            i + 1..skus.get(k + 1).map_or(cells.len(), |n| n.0)
        } else {
            k.checked_sub(1).map_or(0, |j| skus[j].0 + 1)..*i
        };
        let description = cells[span].join(" ");
        if !description.chars().any(char::is_alphabetic) {
            continue;
        }
        let attrs = match parse_line(&description) {
            Parsed::Constraints(cs) => cs
                .into_iter()
                .map(|c| Attr {
                    component: c.component,
                    attr: c.attr.into(),
                    value: c.value,
                    unit: c.unit,
                })
                .collect(),
            Parsed::Unparsed { .. } => vec![],
        };
        out.push(Row {
            sku: s.clone(),
            description,
            file: file.into(),
            page,
            raw_line: cells.join(" "),
            platform: platform.into(),
            attrs,
        });
    }
}

/// boq-core part shape, written in capitals, with 3+ digits (keeps `SFP28`, `Gen12 ASD` out); not a model name.
fn sku(cell: &str) -> Option<String> {
    if cell.to_uppercase() != *cell {
        return None;
    }
    let (base, opt) = split_pn(cell)?;
    let digits = base.bytes().filter(u8::is_ascii_digit).count();
    (base.as_bytes()[0].is_ascii_alphabetic() && digits >= 3 && !model(&base)).then(|| match opt {
        Some(o) => format!("{base}#{o}"),
        None => base,
    })
}

/// Platform from the first of the first 3 readable pages that names one: a cover set as an image or
/// with only a tagline still gets the model from the next page's running header.
pub(crate) fn platform_of(pages: &[crate::pdf_text::Page]) -> Option<String> {
    pages.iter().flatten().take(3).find_map(|l| platform(l))
}

/// First `DL380a Gen11`-style model + generation on the page; else the first bare model (`XD685`).
fn platform(lines: &[Vec<String>]) -> Option<String> {
    let words: Vec<&str> = lines
        .iter()
        .flatten()
        .flat_map(|c| c.split_whitespace())
        .collect();
    let is_gen = |w: &str| {
        w.strip_prefix("Gen")
            .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
    };
    let with_gen = words
        .windows(2)
        .find(|w| model(w[0]) && is_gen(w[1]))
        .map(|w| format!("{} {}", w[0], w[1]));
    with_gen.or_else(|| words.iter().find(|w| model(w)).map(|w| w.to_string()))
}

/// 2-3 capitals, 2-4 digits, at most one lower-case suffix letter: `DL20`, `ML350`, `DL380a`, `XD685`.
fn model(w: &str) -> bool {
    let b = w.as_bytes();
    let l = b.iter().take_while(|c| c.is_ascii_uppercase()).count();
    let d = b[l..].iter().take_while(|c| c.is_ascii_digit()).count();
    let rest = &b[l + d..];
    (2..=3).contains(&l)
        && (2..=4).contains(&d)
        && rest.len() <= 1
        && rest.iter().all(u8::is_ascii_lowercase)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sku_shapes() {
        for s in [
            "P12345-B21",
            "R1234A",
            "S2A41AAE",
            "HA114A1",
            "JL123A",
            "P12345-B21 0D1",
        ] {
            assert!(sku(s).is_some(), "{s}");
        }
        for s in [
            "DL380",
            "DL380a",
            "XD685",
            "SFP28",
            "Gen12",
            "p12345-b21",
            "DDR5-5600",
            "2U",
        ] {
            assert!(sku(s).is_none(), "{s}");
        }
    }

    #[test]
    fn platform_names() {
        let p = |t: &str| platform(&[vec![t.to_string()]]);
        assert_eq!(
            p("HPE ProLiant DL380a Gen12 server").as_deref(),
            Some("DL380a Gen12")
        );
        assert_eq!(
            p("ProLiant Compute DL385 Gen11").as_deref(),
            Some("DL385 Gen11")
        );
        assert_eq!(p("HPE Cray XD685").as_deref(), Some("XD685"));
        assert_eq!(p("Overview only"), None);
    }

    /// Short Gen12 docs: "HPE ProLiant Compute DL360 Gen12" split over cover lines, or only in the page-2 header.
    #[test]
    fn platform_from_compute_title_or_next_page_header() {
        let page = |ls: &[&[&str]]| {
            Some(
                ls.iter()
                    .map(|l| l.iter().map(|c| c.to_string()).collect())
                    .collect(),
            )
        };
        let cover = page(&[
            &["QuickSpecs"],
            &["HPE ProLiant"],
            &["Compute DL360"],
            &["Gen12"],
        ]);
        assert_eq!(platform_of(&[cover]).as_deref(), Some("DL360 Gen12"));
        let pages = [
            None,
            page(&[
                &["QuickSpecs"],
                &["Have feedback on QuickSpecs? We're listening"],
            ]),
            page(&[
                &["QuickSpecs", "HPE ProLiant Compute DL360 Gen12"],
                &["Overview"],
            ]),
        ];
        assert_eq!(platform_of(&pages).as_deref(), Some("DL360 Gen12"));
        let late = [
            page(&[&["a"]]),
            page(&[&["b"]]),
            page(&[&["c"]]),
            page(&[&["DL360 Gen12"]]),
        ];
        assert_eq!(platform_of(&late), None, "only the first 3 readable pages");
    }
}
