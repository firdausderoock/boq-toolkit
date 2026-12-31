//! Number + unit tokens inside one lower-cased spec clause.

use crate::parse::Unit;

pub(crate) struct Tok {
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub value: Option<f64>,
    pub unit: Option<Unit>,
}

/// Longest spelling first; each must end on a non-alphanumeric byte.
const UNITS: &[(&str, Unit)] = &[
    ("gbase", Unit::Gbps),
    ("gbit/s", Unit::Gbps),
    ("gbit", Unit::Gbps),
    ("gb/s", Unit::Gbps),
    ("gbps", Unit::Gbps),
    ("gbe", Unit::Gbps),
    ("ghz", Unit::Ghz),
    ("gb", Unit::Gb),
    ("tb", Unit::Tb),
    ("cores", Unit::Core),
    ("core", Unit::Core),
    ("inti", Unit::Core),
    ("watt", Unit::W),
    ("w", Unit::W),
    ("ports", Unit::Port),
    ("port", Unit::Port),
    ("tahun", Unit::Year),
    ("years", Unit::Year),
    ("year", Unit::Year),
    ("unit", Unit::Count),
    ("buah", Unit::Count),
    ("x", Unit::Count),
    ("u", Unit::U),
];

pub(crate) fn tokens(c: &str) -> Vec<Tok> {
    let b = c.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let fresh = i == 0 || !b[i - 1].is_ascii_alphanumeric();
        if !(b[i].is_ascii_digit() && fresh) {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len()
            && (b[i].is_ascii_digit()
                || (matches!(b[i], b'.' | b',') && b.get(i + 1).is_some_and(u8::is_ascii_digit)))
        {
            i += 1;
        }
        let text = c[start..i].to_string();
        let (unit, end) = unit_at(c, i);
        out.push(Tok {
            start,
            end,
            value: number(&text, unit),
            text,
            unit,
        });
        i = end.max(i);
    }
    out
}

/// Unit after optional spaces, a `-`, or a spelled-out `(tiga)`.
fn unit_at(c: &str, mut i: usize) -> (Option<Unit>, usize) {
    let b = c.as_bytes();
    let num_end = i;
    while i < b.len() && (b[i] == b' ' || b[i] == b'-') {
        i += 1;
    }
    if b.get(i) == Some(&b'(')
        && let Some(close) = c[i..].find(')')
    {
        i += close + 1;
        while b.get(i) == Some(&b' ') {
            i += 1;
        }
    }
    for &(w, u) in UNITS {
        let e = i + w.len();
        if c[i..].starts_with(w) && b.get(e).is_none_or(|x| !x.is_ascii_alphanumeric()) {
            return (Some(u), e);
        }
    }
    (None, num_end)
}

/// `2,4` and `2.4` are decimals; `1.000` is thousands except before GHz; `1.000,5` mixes both.
pub(crate) fn number(t: &str, unit: Option<Unit>) -> Option<f64> {
    let s = if t.contains('.') && t.contains(',') {
        t.replace('.', "").replace(',', ".")
    } else if t.contains('.')
        && unit != Some(Unit::Ghz)
        && t.split('.').skip(1).all(|g| g.len() == 3)
    {
        t.replace('.', "")
    } else {
        t.replace(',', ".")
    };
    s.parse().ok()
}
