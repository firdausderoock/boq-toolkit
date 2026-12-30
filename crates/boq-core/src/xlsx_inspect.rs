//! Structural snapshot of an xlsx package, for lossless round-trip checks.
//! Each feature maps scope (sheet name / "wb") to canonical item strings.

use crate::xml::{self, Node};
use anyhow::{Context, Result};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::path::Path;

pub type Snapshot = BTreeMap<String, BTreeMap<String, Vec<String>>>;

pub const FEATURES: &[&str] = &[
    "sheets",
    "defined_names",
    "print_area",
    "workbook_props",
    "parts",
    "styles_count",
    "media",
    "anchors",
    "merged",
    "col_widths",
    "row_heights",
    "cell_values",
    "formulas",
    "cell_styles",
    "data_validation",
    "cond_format",
    "zoom",
    "sheet_view",
    "page_setup",
    "autofilter",
    "tables",
    "hyperlinks",
    "comments",
    "sheet_props",
    "sheet_elements",
    "ext_lst",
];

/// Features whose items are `KEY=...` and can be excluded per (sheet, KEY).
const KEYED: &[&str] = &["cell_values", "formulas", "cell_styles", "row_heights"];

struct Package {
    parts: BTreeMap<String, Vec<u8>>,
}

struct Rel {
    id: String,
    kind: String,
    target: String,
}

pub(crate) fn rels_path(part: &str) -> String {
    match part.rsplit_once('/') {
        Some((dir, name)) => format!("{dir}/_rels/{name}.rels"),
        None => format!("_rels/{part}.rels"),
    }
}

pub(crate) fn resolve(base: &str, target: &str) -> String {
    if let Some(abs) = target.strip_prefix('/') {
        return abs.to_string();
    }
    let mut segs: Vec<&str> = base
        .rsplit_once('/')
        .map(|(d, _)| d.split('/').collect())
        .unwrap_or_default();
    for s in target.split('/') {
        match s {
            ".." => {
                segs.pop();
            }
            "." | "" => {}
            s => segs.push(s),
        }
    }
    segs.join("/")
}

fn digest(b: &[u8]) -> String {
    let mut s = DefaultHasher::new();
    b.hash(&mut s);
    format!("{:016x}", s.finish())
}

/// Normalise numbers so `1.1000000000000001` and `1.1` compare equal.
fn num(s: &str) -> String {
    s.parse::<f64>()
        .map_or_else(|_| s.to_string(), |f| f.to_string())
}

/// Boolean attrs: absent/"0"/"false" are the same thing.
fn flag(n: &Node, key: &str) -> &'static str {
    match n.attr(key) {
        Some("1" | "true") => "1",
        _ => "",
    }
}

fn a<'a>(n: &'a Node, key: &str) -> &'a str {
    n.attr(key).unwrap_or("")
}

impl Package {
    fn open(path: &Path) -> Result<Self> {
        let f = std::fs::File::open(path).with_context(|| format!("open {}", path.display()))?;
        Self::read(f)
    }

    fn read<R: Read + std::io::Seek>(r: R) -> Result<Self> {
        let mut zip = zip::ZipArchive::new(r).context("not a zip package")?;
        let mut parts = BTreeMap::new();
        for i in 0..zip.len() {
            let mut e = zip.by_index(i)?;
            if e.is_dir() {
                continue;
            }
            let mut buf = Vec::new();
            e.read_to_end(&mut buf)?;
            parts.insert(e.name().trim_start_matches('/').to_string(), buf);
        }
        Ok(Self { parts })
    }

    fn xml(&self, part: &str) -> Option<Node> {
        self.parts
            .get(part)
            .map(|b| xml::parse(&String::from_utf8_lossy(b)))
    }

    fn rels(&self, part: &str) -> Vec<Rel> {
        let Some(doc) = self.xml(&rels_path(part)) else {
            return Vec::new();
        };
        doc.all("Relationship")
            .into_iter()
            .map(|r| {
                let t = a(r, "Target");
                let external = r.attr("TargetMode") == Some("External");
                Rel {
                    id: a(r, "Id").to_string(),
                    kind: a(r, "Type").rsplit('/').next().unwrap_or("").to_string(),
                    target: if external {
                        t.to_string()
                    } else {
                        resolve(part, t)
                    },
                }
            })
            .collect()
    }
}

struct Styles {
    xf: Vec<String>,
    dxf: Vec<String>,
    counts: Vec<String>,
}

fn styles(pkg: &Package) -> Styles {
    let doc = pkg.xml("xl/styles.xml").unwrap_or_default();
    let empty = Node::default();
    let ss = doc.child("styleSheet").unwrap_or(&empty);
    let list = |name: &str| -> Vec<&Node> {
        ss.child(name)
            .map(|n| n.children.iter().collect())
            .unwrap_or_default()
    };
    let numfmts: HashMap<&str, &str> = list("numFmts")
        .into_iter()
        .map(|n| (a(n, "numFmtId"), a(n, "formatCode")))
        .collect();
    let canon = |name: &str| -> Vec<String> {
        list(name)
            .into_iter()
            .map(|n| n.canon_sorted(&[]))
            .collect()
    };
    let (fonts, fills, borders) = (canon("fonts"), canon("fills"), canon("borders"));
    let pick = |v: &[String], i: &str| {
        v.get(i.parse::<usize>().unwrap_or(0))
            .cloned()
            .unwrap_or_default()
    };
    let xf = list("cellXfs")
        .into_iter()
        .map(|x| {
            let id = x.attr("numFmtId").unwrap_or("0");
            let nf = numfmts
                .get(id)
                .map_or_else(|| format!("builtin{id}"), |c| c.to_string());
            let extra: String = x.children.iter().map(|c| c.canon_sorted(&[])).collect();
            format!(
                "nf:{nf}|font:{}|fill:{}|border:{}|{extra}",
                pick(&fonts, a(x, "fontId")),
                pick(&fills, a(x, "fillId")),
                pick(&borders, a(x, "borderId")),
            )
        })
        .collect();
    let counts = [
        "numFmts",
        "fonts",
        "fills",
        "borders",
        "cellStyleXfs",
        "cellXfs",
        "cellStyles",
        "dxfs",
    ]
    .iter()
    .map(|n| format!("{n}={}", list(n).len()))
    .collect();
    let dxf = canon("dxfs");
    Styles { xf, dxf, counts }
}

/// Replace `*DxfId` / `dxfId` indices with the referenced dxf content, so renumbering is not a diff
/// but a dropped or changed format is.
fn resolve_dxf(n: &Node, dxf: &[String]) -> Node {
    let mut n = n.clone();
    for (k, v) in n.attrs.iter_mut() {
        if k.ends_with("DxfId") || k == "dxfId" {
            *v = v
                .parse::<usize>()
                .ok()
                .and_then(|i| dxf.get(i).cloned())
                .unwrap_or_else(|| format!("bad:{v}"));
        }
    }
    n.children = n.children.iter().map(|c| resolve_dxf(c, dxf)).collect();
    n
}

fn shared_strings(pkg: &Package) -> Vec<String> {
    let Some(doc) = pkg.xml("xl/sharedStrings.xml") else {
        return Vec::new();
    };
    doc.all("si").into_iter().map(rich_text).collect()
}

/// Text of `<si>`/`<is>`: direct `<t>` plus `<r><t>`, skipping phonetic runs.
fn rich_text(n: &Node) -> String {
    let mut s = String::new();
    for c in &n.children {
        match c.name.as_str() {
            "t" => s.push_str(&c.text),
            "r" => c.kids("t").for_each(|t| s.push_str(&t.text)),
            _ => {}
        }
    }
    s
}

fn put(snap: &mut Snapshot, feature: &str, scope: &str, item: String) {
    snap.entry(feature.to_string())
        .or_default()
        .entry(scope.to_string())
        .or_default()
        .push(item);
}

pub fn snapshot(path: &Path) -> Result<Snapshot> {
    snap(&Package::open(path)?)
}

pub fn snapshot_bytes(bytes: &[u8]) -> Result<Snapshot> {
    snap(&Package::read(std::io::Cursor::new(bytes))?)
}

fn snap(pkg: &Package) -> Result<Snapshot> {
    let mut snap = Snapshot::new();
    let st = styles(pkg);
    let xf0 = st.xf.first().cloned().unwrap_or_default();
    let xf = |s: &str| {
        st.xf
            .get(s.parse::<usize>().unwrap_or(0))
            .cloned()
            .unwrap_or_default()
    };
    let sst = shared_strings(pkg);

    for (name, bytes) in &pkg.parts {
        let norm: String = name
            .chars()
            .map(|c| if c.is_ascii_digit() { 'N' } else { c })
            .collect();
        put(&mut snap, "parts", "pkg", norm);
        if name.starts_with("xl/media/") {
            put(&mut snap, "media", "pkg", digest(bytes));
        }
    }
    for c in st.counts {
        put(&mut snap, "styles_count", "wb", c);
    }

    let wb_doc = pkg
        .xml("xl/workbook.xml")
        .context("missing xl/workbook.xml")?;
    let wb = wb_doc.child("workbook").context("bad workbook.xml")?;
    for d in wb.all("definedName") {
        // `'BOQ'!$A$1` == `BOQ!$A$1`: quoting style is writer choice
        let item = format!(
            "{}|{}|{}|{}",
            a(d, "name"),
            a(d, "localSheetId"),
            flag(d, "hidden"),
            d.text.replace('\'', "")
        );
        if a(d, "name") == "_xlnm.Print_Area" {
            put(&mut snap, "print_area", "wb", item.clone());
        }
        put(&mut snap, "defined_names", "wb", item);
    }
    for n in ["workbookPr", "bookViews", "calcPr", "workbookProtection"] {
        if let Some(c) = wb.child(n) {
            put(&mut snap, "workbook_props", "wb", c.canon(&[]));
        }
    }
    if let Some(ext) = wb.child("extLst") {
        for e in ext.kids("ext") {
            put(&mut snap, "ext_lst", "wb", a(e, "uri").to_string());
        }
    }

    let wb_rels: HashMap<String, String> = pkg
        .rels("xl/workbook.xml")
        .into_iter()
        .map(|r| (r.id, r.target))
        .collect();
    let empty = Node::default();
    for s in wb.child("sheets").unwrap_or(&empty).kids("sheet") {
        let sheet = a(s, "name").to_string();
        put(
            &mut snap,
            "sheets",
            "wb",
            format!("{sheet}|{}", s.attr("state").unwrap_or("visible")),
        );
        let Some(path) = s.attr("id").and_then(|id| wb_rels.get(id)) else {
            continue;
        };
        let Some(doc) = pkg.xml(path) else { continue };
        let Some(ws) = doc.child("worksheet") else {
            continue;
        };
        let sc = sheet.as_str();

        for c in &ws.children {
            put(&mut snap, "sheet_elements", sc, c.name.clone());
        }
        for m in ws.all("mergeCell") {
            put(&mut snap, "merged", sc, a(m, "ref").to_string());
        }
        if let Some(cols) = ws.child("cols") {
            for c in cols.kids("col") {
                let props = format!(
                    "w={}|cw={}|hid={}|ol={}|st={}",
                    num(a(c, "width")),
                    flag(c, "customWidth"),
                    flag(c, "hidden"),
                    a(c, "outlineLevel"),
                    c.attr("style").map(&xf).unwrap_or_default()
                );
                // writers split/merge equal ranges freely: compare per column.
                // ponytail: columns past 256 kept as one range item; fine for BoQ sheets.
                let lo: u32 = a(c, "min").parse().unwrap_or(0);
                let hi: u32 = a(c, "max").parse().unwrap_or(lo);
                for col in lo..=hi.min(256) {
                    put(&mut snap, "col_widths", sc, format!("c{col}|{props}"));
                }
                if hi > 256 {
                    put(
                        &mut snap,
                        "col_widths",
                        sc,
                        format!("c{}-{hi}|{props}", lo.max(257)),
                    );
                }
            }
        }
        let rels = pkg.rels(path);
        let rel_target = |id: &str| {
            rels.iter()
                .find(|r| r.id == id)
                .map(|r| r.target.clone())
                .unwrap_or_default()
        };
        for row in ws.child("sheetData").unwrap_or(&empty).kids("row") {
            let r = a(row, "r");
            let row_style = if flag(row, "customFormat") == "1" {
                xf(a(row, "s"))
            } else {
                String::new()
            };
            let ht = row.attr("ht").map(num).unwrap_or_default();
            let (ch, hid, ol) = (
                flag(row, "customHeight"),
                flag(row, "hidden"),
                a(row, "outlineLevel"),
            );
            if !(ht.is_empty()
                && ch.is_empty()
                && hid.is_empty()
                && ol.is_empty()
                && row_style.is_empty())
            {
                put(
                    &mut snap,
                    "row_heights",
                    sc,
                    format!("r{r}=ht={ht}|ch={ch}|hid={hid}|ol={ol}|st={row_style}"),
                );
            }
            for c in row.kids("c") {
                let rf = a(c, "r");
                let style = xf(a(c, "s"));
                if style != xf0 {
                    put(&mut snap, "cell_styles", sc, format!("{rf}={style}"));
                }
                if let Some(f) = c.child("f") {
                    put(&mut snap, "formulas", sc, format!("{rf}={}", f.canon(&[])));
                }
                let v = c.child("v").map(|v| v.text.as_str()).unwrap_or("");
                let (kind, val) = match a(c, "t") {
                    "s" => (
                        "s",
                        v.parse::<usize>()
                            .ok()
                            .and_then(|i| sst.get(i).cloned())
                            .unwrap_or_default(),
                    ),
                    "inlineStr" => ("s", c.child("is").map(rich_text).unwrap_or_default()),
                    "str" => ("s", v.to_string()),
                    "b" => ("b", v.to_string()),
                    "e" => ("e", v.to_string()),
                    _ => ("n", if v.is_empty() { String::new() } else { num(v) }),
                };
                if !val.is_empty() {
                    put(&mut snap, "cell_values", sc, format!("{rf}={kind}:{val}"));
                }
            }
        }
        for d in ws.all("dataValidation") {
            put(&mut snap, "data_validation", sc, d.canon(&[]));
        }
        for d in ws.all("conditionalFormatting") {
            put(
                &mut snap,
                "cond_format",
                sc,
                resolve_dxf(d, &st.dxf).canon(&[]),
            );
        }
        for v in ws.all("sheetView") {
            put(
                &mut snap,
                "zoom",
                sc,
                format!(
                    "zs={}|zsn={}|zspl={}|zssl={}|view={}",
                    a(v, "zoomScale"),
                    a(v, "zoomScaleNormal"),
                    a(v, "zoomScalePageLayoutView"),
                    a(v, "zoomScaleSheetLayoutView"),
                    a(v, "view")
                ),
            );
        }
        if let Some(v) = ws.child("sheetViews") {
            put(&mut snap, "sheet_view", sc, v.canon(&[]));
        }
        for n in [
            "pageMargins",
            "pageSetup",
            "printOptions",
            "headerFooter",
            "rowBreaks",
            "colBreaks",
        ] {
            if let Some(c) = ws.child(n) {
                put(&mut snap, "page_setup", sc, c.canon(&["id"]));
            }
        }
        if let Some(f) = ws.child("autoFilter") {
            put(&mut snap, "autofilter", sc, f.canon(&[]));
        }
        for n in [
            "sheetPr",
            "sheetFormatPr",
            "sheetProtection",
            "protectedRanges",
        ] {
            if let Some(c) = ws.child(n) {
                put(&mut snap, "sheet_props", sc, c.canon(&[]));
            }
        }
        if let Some(ext) = ws.child("extLst") {
            for e in ext.kids("ext") {
                put(&mut snap, "ext_lst", sc, a(e, "uri").to_string());
            }
        }
        for h in ws.all("hyperlink") {
            put(
                &mut snap,
                "hyperlinks",
                sc,
                format!(
                    "{}|{}|{}|{}|{}",
                    a(h, "ref"),
                    a(h, "location"),
                    a(h, "display"),
                    a(h, "tooltip"),
                    h.attr("id").map(&rel_target).unwrap_or_default()
                ),
            );
        }
        for rel in &rels {
            let Some(doc) = pkg.xml(&rel.target) else {
                continue;
            };
            match rel.kind.as_str() {
                "table" => {
                    if let Some(t) = doc.child("table") {
                        put(
                            &mut snap,
                            "tables",
                            sc,
                            resolve_dxf(t, &st.dxf).canon(&["id"]),
                        );
                    }
                }
                "comments" => {
                    for c in doc.all("comment") {
                        put(
                            &mut snap,
                            "comments",
                            sc,
                            format!("{}|{}", a(c, "ref"), digest(c.deep_text().as_bytes())),
                        );
                    }
                }
                "drawing" => anchors(pkg, &rel.target, &doc, sc, &mut snap),
                _ => {}
            }
        }
    }

    for (f, scopes) in snap.iter_mut() {
        if f != "sheets" {
            scopes.values_mut().for_each(|v| v.sort());
        }
    }
    Ok(snap)
}

/// Count pictures, not unique media blobs (one file can be anchored twice).
pub(crate) fn sheet_image_count(path: &Path, sheet: &str) -> Result<usize> {
    let pkg = Package::open(path)?;
    let book = pkg.xml("xl/workbook.xml").context("missing workbook")?;
    let id = book
        .all("sheet")
        .into_iter()
        .find(|n| n.attr("name") == Some(sheet))
        .and_then(|s| s.attr("id"))
        .context("missing worksheet id")?;
    let ws = pkg
        .rels("xl/workbook.xml")
        .into_iter()
        .find(|r| r.id == id)
        .context("missing worksheet relationship")?;
    let mut count = 0;
    for rel in pkg
        .rels(&ws.target)
        .into_iter()
        .filter(|r| r.kind == "drawing")
    {
        count += pkg
            .xml(&rel.target)
            .context("missing drawing")?
            .all("pic")
            .len();
    }
    Ok(count)
}

fn anchors(pkg: &Package, part: &str, doc: &Node, sc: &str, snap: &mut Snapshot) {
    let rels = pkg.rels(part);
    let Some(root) = doc.child("wsDr") else {
        return;
    };
    for an in &root.children {
        let c = |n: &str| an.child(n).map(|x| x.canon(&[])).unwrap_or_default();
        let mut objs = String::new();
        for o in &an.children {
            if ["from", "to", "ext", "pos", "clientData"].contains(&o.name.as_str()) {
                continue;
            }
            objs.push_str(&o.name);
            if let Some(id) = o.all("blip").first().and_then(|b| b.attr("embed")) {
                let media = rels
                    .iter()
                    .find(|r| r.id == id)
                    .and_then(|r| pkg.parts.get(&r.target))
                    .map(|b| digest(b))
                    .unwrap_or_else(|| "missing".into());
                objs.push_str(&format!("[img:{media}]"));
            }
            if let Some(x) = o.all("xfrm").first() {
                objs.push_str(&x.canon(&[]));
            }
        }
        put(
            snap,
            "anchors",
            sc,
            format!(
                "{}|{}|{}|{}|{}|{}|{objs}",
                an.name,
                a(an, "editAs"),
                c("from"),
                c("to"),
                c("ext"),
                c("pos")
            ),
        );
    }
}

#[derive(Debug, Serialize)]
pub struct FeatureDiff {
    pub feature: String,
    pub orig: usize,
    pub out: usize,
    pub missing: Vec<String>,
    pub added: Vec<String>,
}

impl FeatureDiff {
    pub fn pass(&self) -> bool {
        self.missing.is_empty() && self.added.is_empty()
    }
}

/// Compare snapshots. `exclude` = (sheet, KEY) pairs for deliberately edited cells/rows.
pub fn compare(
    orig: &Snapshot,
    out: &Snapshot,
    exclude: &BTreeSet<(String, String)>,
) -> Vec<FeatureDiff> {
    FEATURES
        .iter()
        .map(|&f| {
            let flat = |s: &Snapshot| -> Vec<String> {
                s.get(f)
                    .into_iter()
                    .flatten()
                    .flat_map(|(scope, items)| {
                        items
                            .iter()
                            .filter(|i| {
                                !(KEYED.contains(&f)
                                    && i.split_once('=').is_some_and(|(k, _)| {
                                        exclude.contains(&(
                                            scope.clone(),
                                            k.trim_start_matches('r').to_string(),
                                        ))
                                    }))
                            })
                            .map(move |i| format!("{scope}!{i}"))
                    })
                    .collect()
            };
            let (a, b) = (flat(orig), flat(out));
            let (mut missing, mut added) = multiset_diff(&a, &b);
            if f == "sheets" && missing.is_empty() && added.is_empty() && a != b {
                missing.push("order changed".into());
            }
            missing.truncate(200);
            added.truncate(200);
            FeatureDiff {
                feature: f.to_string(),
                orig: a.len(),
                out: b.len(),
                missing,
                added,
            }
        })
        .collect()
}

fn multiset_diff(a: &[String], b: &[String]) -> (Vec<String>, Vec<String>) {
    let mut count: BTreeMap<&str, i64> = BTreeMap::new();
    a.iter().for_each(|x| *count.entry(x).or_default() += 1);
    b.iter().for_each(|x| *count.entry(x).or_default() -= 1);
    let (mut missing, mut added) = (Vec::new(), Vec::new());
    for (k, n) in count {
        let target = if n > 0 { &mut missing } else { &mut added };
        (0..n.abs()).for_each(|_| target.push(k.to_string()));
    }
    (missing, added)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_relative_targets() {
        assert_eq!(
            resolve("xl/worksheets/sheet1.xml", "../drawings/drawing1.xml"),
            "xl/drawings/drawing1.xml"
        );
        assert_eq!(
            resolve("xl/workbook.xml", "worksheets/sheet1.xml"),
            "xl/worksheets/sheet1.xml"
        );
        assert_eq!(
            resolve("xl/workbook.xml", "/xl/styles.xml"),
            "xl/styles.xml"
        );
        assert_eq!(rels_path("xl/workbook.xml"), "xl/_rels/workbook.xml.rels");
    }

    #[test]
    fn multiset_diff_counts_duplicates() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let (m, a) = multiset_diff(&s(&["a", "a", "b"]), &s(&["a", "c"]));
        assert_eq!(m, s(&["a", "b"]));
        assert_eq!(a, s(&["c"]));
    }
}
