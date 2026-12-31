//! Bahasa tender spec lines to typed constraints. Rules only, no I/O.

use crate::num::{number, tokens};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Component {
    Cpu,
    Memory,
    Storage,
    Raid,
    Nic,
    Hba,
    Gpu,
    Psu,
    Rack,
    Warranty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Ge,
    Le,
    Eq,
    Range,
}

/// `Gb`/`Tb` are decimal bytes (1 TB = 1000 GB); `Gbps` is link speed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Gb,
    Tb,
    Ghz,
    Core,
    W,
    Gbps,
    U,
    Port,
    Year,
    Count,
    Level,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Constraint {
    pub component: Component,
    pub attr: &'static str,
    pub op: Op,
    pub value: f64,
    pub value_hi: Option<f64>,
    pub unit: Unit,
    pub equivalent_ok: bool,
    pub note: Option<&'static str>,
    /// Clause of the original line this constraint came from.
    pub raw: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Parsed {
    Constraints(Vec<Constraint>),
    Unparsed { reason: &'static str },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SpecLine {
    pub text: String,
    pub parsed: Parsed,
}

pub const NOT_PARSED: &str = "not parsed";
pub const AMBIGUOUS: &str =
    "ambiguous number: write 1000 or 1.000 for thousands, 2,4 for a decimal";
const DECIMAL_NOTE: &str = "decimal units: 1 TB = 1000 GB";

use Component::*;
const COMPONENTS: &[(&str, Component)] = &[
    ("prosesor", Cpu),
    ("processor", Cpu),
    ("cpu", Cpu),
    ("memori", Memory),
    ("memory", Memory),
    ("ram", Memory),
    ("ssd", Storage),
    ("hdd", Storage),
    ("nvme", Storage),
    ("harddisk", Storage),
    ("hard disk", Storage),
    ("raid", Raid),
    ("nic", Nic),
    ("lan", Nic),
    ("ethernet", Nic),
    ("adapter", Nic),
    ("hba", Hba),
    ("fc", Hba),
    ("fibre channel", Hba),
    ("gpu", Gpu),
    ("accelerator", Gpu),
    ("akselerator", Gpu),
    ("psu", Psu),
    ("catu daya", Psu),
    ("power supply", Psu),
    ("rack", Rack),
    ("rak", Rack),
    ("rackmount", Rack),
    ("garansi", Warranty),
    ("warranty", Warranty),
];

/// (keyword, op, "expandable to" sense). The keyword closest to the number wins.
const OPS: &[(&str, Op, bool)] = &[
    ("antara", Op::Range, false),
    ("tidak lebih dari", Op::Le, false),
    ("maks", Op::Le, false),
    ("maksimal", Op::Le, false),
    ("maximum", Op::Le, false),
    ("paling banyak", Op::Le, false),
    ("hingga", Op::Ge, true),
    ("sampai", Op::Ge, true),
    ("min", Op::Ge, false),
    ("minimal", Op::Ge, false),
    ("minimum", Op::Ge, false),
    ("sekurang-kurangnya", Op::Ge, false),
    ("paling sedikit", Op::Ge, false),
];

const RAID_LEVELS: &[f64] = &[0.0, 1.0, 5.0, 6.0, 10.0, 50.0, 60.0];

/// Splits input into non-empty requirement lines and parses each one.
pub fn parse(input: &str) -> Vec<SpecLine> {
    input
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| SpecLine {
            text: l.to_string(),
            parsed: parse_line(l),
        })
        .collect()
}

pub fn parse_line(line: &str) -> Parsed {
    // DOCX text carries no-break and narrow no-break spaces
    let line = &line.replace(['\u{a0}', '\u{202f}'], " ");
    let lower = line.to_ascii_lowercase();
    if spaced_thousands(&lower) {
        return Parsed::Unparsed { reason: AMBIGUOUS };
    }
    let equivalent_ok = find_word(&lower, "setara").is_some();
    let mut comp = None;
    let mut out = Vec::new();
    let (mut op, mut expand) = (Op::Eq, false);
    for (cs, ce, fresh) in clauses(&lower) {
        let c = &lower[cs..ce];
        let raw = line[cs..ce].trim().to_string();
        // each `dan` part names its own component; `minimal` carries over `dan` and `/`, `hingga` does not
        comp = first_component(c).or(comp);
        if fresh || expand {
            (op, expand) = (Op::Eq, false);
        }
        let toks = tokens(c);
        let (mut prev, mut k) = (0, 0);
        while k < toks.len() {
            let t = &toks[k];
            let before = &c[prev..t.start];
            if let Some((o, e)) = op_in(before) {
                (op, expand) = (o, e);
            }
            let (mut lo, mut hi, mut end, mut unit, mut this_op) =
                (t.value, None, t.end, t.unit, op);
            let next = toks.get(k + 1);
            // the low end takes the high end's unit: `800 s/d 1.600 W`, `512 GB – 2 TB`
            let lo_as = |n: &crate::num::Tok| match (t.unit, n.unit) {
                (None, u) => number(&t.text, u),
                (Some(a), Some(b)) if a != b => lo.and_then(|v| in_bytes(v, a, b)),
                _ => lo,
            };
            // without `antara` the ends must rise, so `Xeon 6430 - 32 core` is not 32–6430;
            // RAID levels (`RAID 1 - 4 GB cache`) are never a range
            let joined = next.filter(|n| {
                op == Op::Range
                    || (comp != Some(Raid)
                        && range_pair(&c[t.end..n.start], t.unit, n.unit)
                        && lo_as(n).zip(n.value).is_some_and(|(a, b)| a < b))
            });
            if let Some(n) = joined {
                lo = lo_as(n);
                hi = Some(n.value.unwrap_or(f64::NAN));
                (end, unit, this_op) = (n.end, n.unit.or(t.unit), Op::Range);
                if op == Op::Range {
                    op = Op::Eq;
                }
                k += 1;
            }
            k += 1;
            prev = end;
            let after = &c[end..toks.get(k).map_or(c.len(), |n| n.start)];
            let this_op = if this_op != Op::Range && find_word(after, "atau lebih").is_some() {
                Op::Ge
            } else {
                this_op
            };
            // `2,4 GHz / 3,8 GHz turbo`, `(turbo 3,8 GHz)`: a turbo clock is not a base-clock constraint
            if unit == Some(Unit::Ghz) && turbo(before, after, k == toks.len()) {
                continue;
            }
            let Some(component) = comp.or(unit.and_then(fallback)) else {
                continue;
            };
            let component = unit.map_or(component, |u| rebind(component, u));
            // `2 (dua) prosesor` is a CPU count whatever the clause names; `EPYC 9354 processor` is a model
            let component = if unit == Some(Unit::Count) && cpu_word(&c[t.start..end]) {
                if lo.is_some_and(|v| v > 8.0) {
                    continue;
                }
                Cpu
            } else {
                component
            };
            // `Memori minimal 256 GB maksimal 2 TB`: the upper value is how far it expands, not a cap
            let (this_op, expand) = if component == Memory
                && this_op == Op::Le
                && matches!(unit, Some(Unit::Gb | Unit::Tb))
                && out.iter().any(|c: &Constraint| {
                    c.component == Memory && c.attr == "capacity" && c.op == Op::Ge
                }) {
                (Op::Ge, true)
            } else {
                (this_op, expand)
            };
            let push = |out: &mut Vec<Constraint>, op, value, unit| {
                out.push(Constraint {
                    component,
                    attr: attr(component, unit, expand),
                    op,
                    value,
                    value_hi: hi,
                    unit,
                    equivalent_ok,
                    note: matches!(unit, Unit::Gb | Unit::Tb).then_some(DECIMAL_NOTE),
                    raw: raw.clone(),
                })
            };
            match unit {
                Some(Unit::Gb) if matches!(component, Nic | Hba) => {
                    push(&mut out, this_op, lo.unwrap_or(f64::NAN), Unit::Gbps)
                }
                Some(u) => push(&mut out, this_op, lo.unwrap_or(f64::NAN), u),
                None if component == Raid => {
                    for lvl in t
                        .text
                        .split(',')
                        .filter_map(|s| s.parse::<f64>().ok())
                        .filter(|l| RAID_LEVELS.contains(l))
                    {
                        push(&mut out, Op::Eq, lvl, Unit::Level);
                    }
                }
                None => {}
            }
        }
    }
    // an unreadable value (`3,840 TB`) makes the whole line Unverified, never a dropped or guessed constraint
    if out
        .iter()
        .any(|c| !c.value.is_finite() || c.value_hi.is_some_and(|h| !h.is_finite()))
    {
        Parsed::Unparsed { reason: AMBIGUOUS }
    } else if out.is_empty() {
        Parsed::Unparsed { reason: NOT_PARSED }
    } else {
        Parsed::Constraints(out)
    }
}

pub(crate) fn attr(c: Component, u: Unit, expand: bool) -> &'static str {
    use Unit::*;
    match (u, c) {
        (Gb | Tb, _) if expand => "max_capacity",
        (Gb | Tb, Raid) => "cache",
        (Gb | Tb, Gpu) => "memory",
        (Gb | Tb, _) => "capacity",
        (Ghz, _) => "clock",
        (Core, _) => "cores",
        (W, _) => "power",
        (Gbps, _) => "speed",
        (U, _) => "height",
        (Port, _) => "ports",
        (Year, _) => "years",
        (Count, _) => "count",
        (Level, _) => "level",
    }
}

/// Text between two numbers that joins them into one range: `16–32 core`, `1U – 2U`, `3 s/d 5 tahun`.
/// The high end must carry the unit, so `10 - 35 derajat` stays unparsed. `hingga` joins only a
/// bare low end: `512 GB hingga 4 TB` keeps its "expandable to" sense.
fn range_pair(sep: &str, a: Option<Unit>, b: Option<Unit>) -> bool {
    let sep = sep.trim();
    let joins = matches!(
        sep,
        "-" | "–" | "—" | "s/d" | "sd" | "s.d." | "s.d" | "sampai" | "sampai dengan"
    ) || (sep == "hingga" && a.is_none());
    let Some(b) = b else { return false };
    joins && a.is_none_or(|a| a == b || in_bytes(1.0, a, b).is_some())
}

/// GB and TB are decimal (1 TB = 1000 GB); `None` for any other unit pair.
fn in_bytes(v: f64, from: Unit, to: Unit) -> Option<f64> {
    match (from, to) {
        (Unit::Gb, Unit::Tb) => Some(v / 1000.0),
        (Unit::Tb, Unit::Gb) => Some(v * 1000.0),
        _ => None,
    }
}

fn fallback(u: Unit) -> Option<Component> {
    use Unit::*;
    match u {
        Ghz | Core => Some(Cpu),
        W => Some(Psu),
        U => Some(Rack),
        Year => Some(Warranty),
        Port | Gbps => Some(Nic),
        _ => None,
    }
}

/// A unit that cannot belong to the clause's component moves to its own: years on a PSU, W on a warranty.
fn rebind(c: Component, u: Unit) -> Component {
    use Unit::*;
    let fits = match u {
        Year => matches!(c, Warranty | Storage),
        W => matches!(c, Psu | Cpu | Gpu),
        Ghz | Core => matches!(c, Cpu | Gpu),
        U => c == Rack,
        _ => true,
    };
    if fits { c } else { fallback(u).unwrap_or(c) }
}

/// `turbo`/`boost` between the previous value and this clock (`(turbo 3,8 GHz)`), or right after the
/// clause's last clock (`3,8 GHz turbo`). `2,4 GHz turbo boost` alone is skipped too: Unverified, never base 2.4.
fn turbo(before: &str, after: &str, last: bool) -> bool {
    let named = |s: &str| ["turbo", "boost"].iter().any(|w| find_word(s, w).is_some());
    let a = after.trim_start();
    named(before) || (last && (a.starts_with("turbo") || a.starts_with("boost")))
}

fn cpu_word(s: &str) -> bool {
    ["prosesor", "processor", "cpu"]
        .iter()
        .any(|w| find_word(s, w).is_some())
}

fn first_component(c: &str) -> Option<Component> {
    let hit = COMPONENTS
        .iter()
        .filter_map(|&(w, k)| find_word(c, w).map(|p| (p, k)))
        .min_by_key(|&(p, _)| p);
    hit.map(|(_, k)| k)
        .or_else(|| find_word(c, "port").map(|_| Nic))
}

const SYMBOLS: &[(&str, Op)] = &[(">=", Op::Ge), ("≥", Op::Ge), ("<=", Op::Le), ("≤", Op::Le)];

fn op_in(ctx: &str) -> Option<(Op, bool)> {
    let words = OPS
        .iter()
        .filter_map(|&(w, o, e)| find_word(ctx, w).map(|p| (p, o, e)));
    let symbols = SYMBOLS
        .iter()
        .filter_map(|&(s, o)| ctx.rfind(s).map(|p| (p, o, false)));
    words
        .chain(symbols)
        .max_by_key(|&(p, ..)| p)
        .map(|(_, o, e)| (o, e))
}

/// (start, end, fresh operator scope). `;` and `,` + whitespace (a bare `2,4` is a decimal comma) open a
/// fresh scope. `dan`/`and` (not in `antara X dan Y`) and `/` with a value and unit on both sides
/// (`2,4 GHz / 3,8 GHz`, not `10/25 GbE` or `s/d`) split too but keep the operator.
fn clauses(s: &str) -> Vec<(usize, usize, bool)> {
    let b = s.as_bytes();
    let toks = tokens(s);
    let slash = |i: usize| {
        let a = toks.iter().rev().find(|t| t.end <= i);
        let z = toks.iter().find(|t| t.start > i);
        a.zip(z).is_some_and(|(a, z)| {
            a.unit.is_some()
                && z.unit.is_some()
                && s[a.end..i].trim().is_empty()
                && s[i + 1..z.start].trim().is_empty()
        })
    };
    // (position, separator length, fresh scope after it)
    let mut cuts: Vec<(usize, usize, bool)> = b
        .iter()
        .enumerate()
        .filter_map(|(i, &ch)| match ch {
            b';' => Some((i, 1, true)),
            b',' if b.get(i + 1).is_some_and(u8::is_ascii_whitespace) => Some((i, 1, true)),
            b'/' if slash(i) => Some((i, 1, false)),
            _ => None,
        })
        .chain(
            ["dan", "and"]
                .iter()
                .flat_map(|w| find_words(s, w).map(|p| (p, 3, false))),
        )
        .collect();
    cuts.sort_unstable();
    // `antara 480 dan 960 GB`: a `dan` right after the first range end joins, it does not split
    let range_dan = |st: usize, i: usize| {
        find_word(&s[st..i], "antara").is_some_and(|a| {
            toks.iter()
                .filter(|t| t.start > st + a && t.end <= i)
                .count()
                == 1
        })
    };
    let (mut out, mut st, mut fresh) = (Vec::new(), 0, true);
    for (i, len, f) in cuts {
        if len == 3 && range_dan(st, i) {
            continue;
        }
        out.push((st, i, fresh));
        (st, fresh) = (i + len, f);
    }
    out.push((st, b.len(), fresh));
    out
}

/// `1 000 W`, `2 800 W`: a 1-3 digit word then a word opening with exactly 3 digits. Thousands or two numbers.
fn spaced_thousands(s: &str) -> bool {
    let w: Vec<&[u8]> = s.split_whitespace().map(str::as_bytes).collect();
    w.windows(2).any(|p| {
        (1..=3).contains(&p[0].len())
            && p[0].iter().all(u8::is_ascii_digit)
            && p[1].len() >= 3
            && p[1][..3].iter().all(u8::is_ascii_digit)
            && p[1].get(3).is_none_or(|c| !c.is_ascii_digit())
    })
}

/// First match of `w` in `hay` with no letter or digit on either side.
pub(crate) fn find_word(hay: &str, w: &str) -> Option<usize> {
    find_words(hay, w).next()
}

/// Every match of `w` in `hay` with no letter or digit on either side.
fn find_words<'a>(hay: &'a str, w: &'a str) -> impl Iterator<Item = usize> + 'a {
    let b = hay.as_bytes();
    hay.match_indices(w).map(|(s, _)| s).filter(move |&s| {
        (s == 0 || !b[s - 1].is_ascii_alphanumeric())
            && b.get(s + w.len())
                .is_none_or(|c| !c.is_ascii_alphanumeric())
    })
}

#[cfg(test)]
#[path = "parse_tests.rs"]
mod tests;
