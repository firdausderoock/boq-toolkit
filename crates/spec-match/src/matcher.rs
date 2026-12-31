//! Spec constraints against indexed QuickSpecs rows: one verdict per constraint and platform. Every Meets is cited.

use crate::index::{Library, Row};
use crate::parse::{Component, Constraint, Op, Parsed, SpecLine, Unit, find_word};
use serde::Serialize;
use std::collections::BTreeMap;

/// Where a row was read. Fields are private and `new` rejects empty parts, so every `Candidate`
/// (and so every `Meets`) carries a real file, page and source line.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Citation {
    file: String,
    page: u32,
    raw_line: String,
}

impl Citation {
    pub fn new(file: &str, page: u32, raw_line: &str) -> Option<Self> {
        (!file.is_empty() && page > 0 && !raw_line.trim().is_empty()).then(|| Self {
            file: file.into(),
            page,
            raw_line: raw_line.into(),
        })
    }
    pub fn file(&self) -> &str {
        &self.file
    }
    pub fn page(&self) -> u32 {
        self.page
    }
    pub fn raw_line(&self) -> &str {
        &self.raw_line
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Candidate {
    pub sku: String,
    pub description: String,
    pub platform: String,
    /// Row value that was compared, in the constraint's unit.
    pub value: f64,
    pub citation: Citation,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum Verdict {
    /// Closest fit first; `1 + more.len()` is at most the requested top N.
    Meets {
        best: Candidate,
        more: Vec<Candidate>,
    },
    /// Rows have this attribute but none satisfies it; the nearest one.
    CannotMeet {
        near_miss: Candidate,
    },
    Unverified {
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MatchResult {
    /// Spec line as pasted.
    pub line: String,
    /// `None` when the line was not parsed.
    pub constraint: Option<Constraint>,
    /// `None` when no searched platform has rows of the component, or the line was not parsed.
    pub platform: Option<String>,
    /// The line says `setara`: an equivalent is acceptable.
    pub equivalent_ok: bool,
    pub verdict: Verdict,
}

#[derive(Debug, Clone, Serialize)]
pub struct Matches {
    pub results: Vec<MatchResult>,
    /// Files searched after the platform filter: "Cannot meet" means "not in these files".
    pub searched_files: Vec<String>,
}

/// Verdicts per spec line, constraint and platform (platforms sorted by name). `platforms` filters
/// rows by exact platform name, case-insensitive; empty searches all. `top_n` caps Meets candidates.
pub fn match_lines(lines: &[SpecLine], lib: &Library, platforms: &[&str], top_n: usize) -> Matches {
    let wanted =
        |p: &str| platforms.is_empty() || platforms.iter().any(|f| f.eq_ignore_ascii_case(p));
    let searched_files = lib
        .report
        .file_info
        .iter()
        .filter(|f| f.error.is_none() && wanted(&f.platform))
        .map(|f| f.file.clone())
        .collect();
    let rows: Vec<&Row> = lib.rows.iter().filter(|r| wanted(&r.platform)).collect();
    let mut results = Vec::new();
    for l in lines {
        let lower = l.text.to_ascii_lowercase();
        let cs = match &l.parsed {
            Parsed::Constraints(cs) => cs,
            Parsed::Unparsed { reason } => {
                results.push(MatchResult {
                    line: l.text.clone(),
                    constraint: None,
                    platform: None,
                    equivalent_ok: find_word(&lower, "setara").is_some(),
                    verdict: unverified(reason),
                });
                continue;
            }
        };
        for c in cs {
            let vendor = (c.component == Component::Cpu && !c.equivalent_ok)
                .then(|| vendor(&lower))
                .flatten();
            // one part must meet every value the line asks of that component: "4 port 25 GbE" is one card.
            // A line asking one attribute of the component twice names several parts
            // ("2 port 10GbE dan 2 port 25GbE"): then only values from the same clause belong to this part.
            let several = cs.iter().any(|a| {
                a.component == c.component
                    && cs
                        .iter()
                        .filter(|b| b.component == a.component && b.attr == a.attr)
                        .count()
                        > 1
            });
            let siblings: Vec<&Constraint> = cs
                .iter()
                .filter(|s| s.component == c.component && s.attr != c.attr)
                .filter(|s| !several || s.raw == c.raw)
                .collect();
            let iface = (c.component == Component::Storage)
                .then(|| interface(&lower))
                .flatten();
            let mut by_platform: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
            for r in rows
                .iter()
                .filter(|r| r.attrs.iter().any(|a| a.component == c.component))
            {
                by_platform.entry(&r.platform).or_default().push(r);
            }
            let mut push = |platform: Option<&str>, verdict| {
                results.push(MatchResult {
                    line: l.text.clone(),
                    constraint: Some(c.clone()),
                    platform: platform.map(Into::into),
                    equivalent_ok: c.equivalent_ok,
                    verdict,
                })
            };
            if by_platform.is_empty() {
                push(
                    None,
                    unverified(&format!(
                        "no {} rows in the searched files",
                        name(c.component)
                    )),
                );
            }
            for (p, rs) in by_platform {
                let need = Need {
                    siblings: &siblings,
                    vendor,
                    iface,
                };
                push(Some(p), verdict(c, &rs, &need, top_n.max(1)));
            }
        }
    }
    Matches {
        results,
        searched_files,
    }
}

/// What a fitting row must also satisfy beyond the constraint itself.
struct Need<'a> {
    /// Other values the same line asks of the same component; a row that states one of them must meet it.
    siblings: &'a [&'a Constraint],
    vendor: Option<&'static str>,
    /// Storage interface the line names (`nvme`, `sas`, `sata`); the row description must name it too.
    iface: Option<&'static str>,
}

fn verdict(c: &Constraint, rows: &[&Row], need: &Need, top_n: usize) -> Verdict {
    let vendor = need.vendor;
    // (overshoot or miss distance, raw line length = citation clarity, candidate)
    let (mut fits, mut misses, mut partial, mut other_vendor) = (vec![], vec![], vec![], vec![]);
    for r in rows {
        let Some(citation) = Citation::new(&r.file, r.page, &r.raw_line) else {
            continue;
        };
        let best = r
            .attrs
            .iter()
            .filter(|a| a.component == c.component && a.attr == c.attr)
            .filter_map(|a| in_unit(a.value, a.unit, c.unit))
            .map(|v| (score(c, v), v))
            .min_by(|a, b| a.0.0.total_cmp(&b.0.0).then(a.0.1.total_cmp(&b.0.1)));
        let Some(((miss, over), value)) = best else {
            continue;
        };
        let cand = Candidate {
            sku: r.sku.clone(),
            description: r.description.clone(),
            platform: r.platform.clone(),
            value,
            citation,
        };
        // shorter source line = clearer citation
        let clarity = r.raw_line.len();
        let lower = r.description.to_ascii_lowercase();
        // a miss is a miss whatever the vendor; a fit from the other vendor is only a vendor question
        let other = vendor.is_some_and(|v| self::vendor(&lower) != Some(v));
        let whole = need.siblings.iter().all(|s| sibling_ok(s, r))
            && need.iface.is_none_or(|i| find_word(&lower, i).is_some());
        if miss > 0.0 {
            misses.push((miss, clarity, cand));
        } else if !whole {
            partial.push((over, clarity, cand));
        } else if other {
            other_vendor.push(cand.sku);
        } else {
            fits.push((over, clarity, cand));
        }
    }
    let rank = |mut v: Vec<(f64, usize, Candidate)>| {
        v.sort_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then(a.1.cmp(&b.1))
                .then(a.2.sku.cmp(&b.2.sku))
        });
        v.into_iter().map(|t| t.2)
    };
    let mut fits: Vec<Candidate> = rank(fits).take(top_n).collect();
    if !fits.is_empty() {
        let best = fits.remove(0);
        return Verdict::Meets { best, more: fits };
    }
    if let Some(v) = vendor.filter(|_| !other_vendor.is_empty()) {
        return unverified(&format!(
            "the line names {v} without 'setara'; {} not confirmed {v}",
            other_vendor.join(", ")
        ));
    }
    match rank(misses).next() {
        // a memory row is one module: a bigger total may still be reachable with more modules
        Some(m) if c.component == Component::Memory && c.attr == "capacity" => {
            unverified(&format!(
                "largest module {} is {} {}; total capacity depends on the module count",
                m.sku,
                m.value,
                unit(c.unit)
            ))
        }
        // controller SKU rows rarely name their RAID levels; the levels sit in the controller text
        _ if c.component == Component::Raid && c.attr == "level" => unverified(&format!(
            "no SKU row names RAID {}; check the controller's supported RAID levels in the QuickSpecs text",
            c.value
        )),
        Some(near_miss) => Verdict::CannotMeet { near_miss },
        // rows meet this value but miss another part of the line: nearest is the best of those
        None => match rank(partial).next() {
            Some(near_miss) => Verdict::CannotMeet { near_miss },
            None => unverified(&format!("no {} {} value found", name(c.component), c.attr)),
        },
    }
}

/// `true` when the row does not state the sibling's attribute, or one of its values meets it.
fn sibling_ok(s: &Constraint, r: &Row) -> bool {
    let vs: Vec<f64> = r
        .attrs
        .iter()
        .filter(|a| a.component == s.component && a.attr == s.attr)
        .filter_map(|a| in_unit(a.value, a.unit, s.unit))
        .collect();
    vs.is_empty() || vs.iter().any(|&v| score(s, v).0 == 0.0)
}

/// The one storage interface a line names; `None` when it names none or several (`SAS/SATA`).
fn interface(lower: &str) -> Option<&'static str> {
    let named: Vec<&str> = ["nvme", "sas", "sata"]
        .into_iter()
        .filter(|w| find_word(lower, w).is_some())
        .collect();
    match named[..] {
        [one] => Some(one),
        _ => None,
    }
}

/// (distance outside the allowed interval, overshoot inside it); both 0 = exact fit.
fn score(c: &Constraint, v: f64) -> (f64, f64) {
    let (lo, hi) = match c.op {
        Op::Ge => (c.value, f64::INFINITY),
        Op::Le => (f64::NEG_INFINITY, c.value),
        Op::Eq => (c.value, c.value),
        Op::Range => (c.value, c.value_hi.unwrap_or(c.value)),
    };
    let eps = 1e-9 * c.value.abs().max(1.0);
    let miss = if v < lo - eps {
        lo - v
    } else if v > hi + eps {
        v - hi
    } else {
        0.0
    };
    let over = if lo.is_finite() { v - lo } else { hi - v };
    (miss, over.max(0.0))
}

fn in_unit(v: f64, from: Unit, to: Unit) -> Option<f64> {
    match (from, to) {
        _ if from == to => Some(v),
        (Unit::Tb, Unit::Gb) => Some(v * 1000.0),
        (Unit::Gb, Unit::Tb) => Some(v / 1000.0),
        _ => None,
    }
}

/// CPU vendor named in lower-case text; `None` when neither or both are named.
fn vendor(lower: &str) -> Option<&'static str> {
    let has = |ws: &[&str]| ws.iter().any(|w| find_word(lower, w).is_some());
    match (has(&["intel", "xeon"]), has(&["amd", "epyc"])) {
        (true, false) => Some("Intel"),
        (false, true) => Some("AMD"),
        _ => None,
    }
}

fn unverified(reason: &str) -> Verdict {
    Verdict::Unverified {
        reason: reason.into(),
    }
}

pub(crate) fn name(c: Component) -> String {
    format!("{c:?}").to_lowercase()
}

pub(crate) fn unit(u: Unit) -> String {
    format!("{u:?}").to_uppercase()
}
