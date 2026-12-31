//! Bahasa tender spec lines to typed constraints. Rules only, no I/O.

use crate::num::tokens;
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
    let lower = line.to_ascii_lowercase();
    let equivalent_ok = find_word(&lower, "setara").is_some();
    let mut comp = None;
    let mut out = Vec::new();
    for (cs, ce) in clauses(&lower) {
        let c = &lower[cs..ce];
        let raw = line[cs..ce].trim().to_string();
        comp = first_component(c).or(comp);
        let toks = tokens(c);
        let (mut op, mut expand, mut prev, mut k) = (Op::Eq, false, 0, 0);
        while k < toks.len() {
            let t = &toks[k];
            if let Some((o, e)) = op_in(&c[prev..t.start]) {
                (op, expand) = (o, e);
            }
            let (mut hi, mut end, mut unit, this_op) = (None, t.end, t.unit, op);
            if op == Op::Range
                && let Some(n) = toks.get(k + 1)
            {
                (hi, end, unit) = (n.value, n.end, unit.or(n.unit));
                (op, k) = (Op::Eq, k + 1);
            }
            k += 1;
            prev = end;
            let after = &c[end..toks.get(k).map_or(c.len(), |n| n.start)];
            let this_op = if this_op != Op::Range && find_word(after, "atau lebih").is_some() {
                Op::Ge
            } else {
                this_op
            };
            let Some(component) = comp.or(unit.and_then(fallback)) else {
                continue;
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
                    push(&mut out, this_op, t.value.unwrap_or(f64::NAN), Unit::Gbps)
                }
                Some(u) => push(&mut out, this_op, t.value.unwrap_or(f64::NAN), u),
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
    out.retain(|c| c.value.is_finite());
    if out.is_empty() {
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

fn first_component(c: &str) -> Option<Component> {
    let hit = COMPONENTS
        .iter()
        .filter_map(|&(w, k)| find_word(c, w).map(|p| (p, k)))
        .min_by_key(|&(p, _)| p);
    hit.map(|(_, k)| k)
        .or_else(|| find_word(c, "port").map(|_| Nic))
}

fn op_in(ctx: &str) -> Option<(Op, bool)> {
    OPS.iter()
        .filter_map(|&(w, o, e)| find_word(ctx, w).map(|p| (p, o, e)))
        .max_by_key(|&(p, ..)| p)
        .map(|(_, o, e)| (o, e))
}

/// Splits on `;` and on `,` followed by whitespace (a bare `2,4` is a decimal comma).
fn clauses(s: &str) -> Vec<(usize, usize)> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut st = 0;
    for (i, &ch) in b.iter().enumerate() {
        if ch == b';' || (ch == b',' && b.get(i + 1).is_some_and(u8::is_ascii_whitespace)) {
            out.push((st, i));
            st = i + 1;
        }
    }
    out.push((st, b.len()));
    out
}

/// First match of `w` in `hay` with no letter or digit on either side.
pub(crate) fn find_word(hay: &str, w: &str) -> Option<usize> {
    let b = hay.as_bytes();
    let mut from = 0;
    while let Some(i) = hay[from..].find(w) {
        let (s, e) = (from + i, from + i + w.len());
        if (s == 0 || !b[s - 1].is_ascii_alphanumeric())
            && b.get(e).is_none_or(|c| !c.is_ascii_alphanumeric())
        {
            return Some(s);
        }
        from = s + 1;
    }
    None
}

#[cfg(test)]
#[path = "parse_tests.rs"]
mod tests;
