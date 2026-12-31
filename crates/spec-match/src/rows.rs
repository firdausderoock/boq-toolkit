//! Text lines to SKU rows, and the platform name from a title page. Shape rules only, no page layout.

use crate::index::{Attr, Row};
use crate::num::tokens;
use crate::parse::{Component, Unit, attr, find_word};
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
        let attrs = attrs(&description.to_ascii_lowercase());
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

/// Accessories carry the watts, speeds or counts of the part they connect, not their own.
const ACCESSORY: &[&str] = &[
    "cable",
    "cord",
    "lug",
    "battery",
    "capacitor",
    "bracket",
    "blank",
    "enablement",
    "transceiver",
];

/// Product kind of a SKU row; first rule that matches wins: HBA before the generic `adapter`, RAID before `CPU`
/// (`Virtual RAID on CPU`), storage before `warranty` (`3-year Warranty ... HDD`).
const KINDS: &[(Component, &[&str])] = &[
    (
        Component::Hba,
        &["fibre channel", "host bus adapter", "hba", "fc"],
    ),
    (Component::Gpu, &["accelerator", "gpu"]),
    (Component::Raid, &["controller", "smart array", "raid"]),
    (Component::Cpu, &["processor", "cpu"]),
    (Component::Memory, &["memory", "dimm", "rdimm"]),
    (Component::Storage, &["ssd", "hdd", "nvme", "drive"]),
    (Component::Psu, &["power supply"]),
    (Component::Nic, &["adapter", "ethernet", "nic"]),
    (Component::Warranty, &["tech care", "care pack", "warranty"]),
];

/// Row values typed by the row's product kind, not by the nearest keyword: a `1600W ... Lug Kit` is no PSU,
/// a `3-year ... SaaS` is no warranty, an `8GB Cache ... Controller` is RAID cache. `U` is always the chassis
/// height; a bare `2x` is never a component count; a speed on a row with no kind word (`BCM 57414 10/25GbE`)
/// is a NIC.
fn attrs(lower: &str) -> Vec<Attr> {
    let has = |ws: &[&str]| ws.iter().any(|w| find_word(lower, w).is_some());
    let accessory = has(ACCESSORY);
    // `NVMe` on an adapter is a protocol (`NVMe-oF Offload Adapter`, `12Gb NVMe 2-port Adapter`), never a drive:
    // with Ethernet it is a NIC, otherwise it has no kind (its `12Gb` is no capacity and no network speed)
    let kind = if accessory {
        None
    } else if has(&["adapter"]) && has(&["nvme"]) {
        has(&["ethernet", "nic"]).then_some(Component::Nic)
    } else {
        KINDS.iter().find(|(_, ws)| has(ws)).map(|&(k, _)| k)
    };
    let toks = tokens(lower);
    // a no-kind row with a link speed is a NIC (`BCM 57414 10/25GbE 2p`); its ports count too
    let link = !accessory && toks.iter().any(|t| t.unit == Some(Unit::Gbps));
    toks.into_iter()
        .filter_map(|t| {
            let level = kind == Some(Component::Raid)
                && t.unit.is_none()
                && lower[..t.start].trim_end().ends_with("raid");
            // compact tables write ports as `2p` / `4p`
            let ports = t.unit.is_none()
                && lower.as_bytes().get(t.end) == Some(&b'p')
                && lower
                    .as_bytes()
                    .get(t.end + 1)
                    .is_none_or(|b| !b.is_ascii_alphanumeric());
            let unit = if level {
                Some(Unit::Level)
            } else if ports {
                Some(Unit::Port)
            } else {
                t.unit
            };
            let (component, unit) = match (unit?, kind) {
                (Unit::Count, _) => return None,
                (Unit::U, _) => (Component::Rack, Unit::U),
                (Unit::Gbps | Unit::Port, None) if link => (Component::Nic, unit?),
                (Unit::Gb, Some(k @ (Component::Nic | Component::Hba))) => (k, Unit::Gbps),
                (u, Some(k)) => (k, u),
                _ => return None,
            };
            Some(Attr {
                component,
                attr: attr(component, unit, false).into(),
                value: t.value?,
                unit,
            })
        })
        .collect()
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

    /// Real QuickSpecs description shapes: values belong to the product kind of the row, not the nearest keyword.
    #[test]
    fn row_attrs_follow_the_product_kind() {
        let a = |d: &str| -> Vec<(Component, String, f64, Unit)> {
            attrs(&d.to_ascii_lowercase())
                .into_iter()
                .map(|a| (a.component, a.attr, a.value, a.unit))
                .collect()
        };
        use Component::*;
        let one = |c, at: &str, v, u| vec![(c, at.to_string(), v, u)];
        assert_eq!(a("HPE 1600W -48VDC Power Cable Lug Kit"), vec![]);
        assert_eq!(
            a("HPE 96W Smart Storage Lithium-ion Battery with 145mm Cable Kit"),
            vec![]
        );
        assert_eq!(
            a("HPE Compute Ops Management Standard 3-year Upfront ProLiant SaaS"),
            vec![]
        );
        assert_eq!(
            a("HPE ProLiant DL320 Gen11 2x Type-p NVMe Cable Kit"),
            vec![]
        );
        assert_eq!(
            a("HPE 1600W Flex Slot Platinum Hot Plug Low Halogen Power Supply Kit"),
            one(Psu, "power", 1600.0, Unit::W)
        );
        assert_eq!(
            a("HPE MR408i-o Gen11 x8 Lanes 4GB Cache OCP SPDM Storage Controller"),
            one(Raid, "cache", 4.0, Unit::Gb)
        );
        assert_eq!(
            a("Intel Virtual RAID on CPU RAID 1 FIO Software for HPE"),
            one(Raid, "level", 1.0, Unit::Level)
        );
        assert_eq!(
            a(
                "HPE 2.4TB SAS 12G Mission Critical 10K SFF BC 3-year Warranty 512e Multi Vendor HDD"
            ),
            vec![
                (Storage, "capacity".into(), 2.4, Unit::Tb),
                (Storage, "years".into(), 3.0, Unit::Year)
            ]
        );
        assert_eq!(
            a("HPE 3 Year Tech Care Essential DL380 Gen11 HW Service"),
            one(Warranty, "years", 3.0, Unit::Year)
        );
        assert_eq!(
            a("HPE SN1610Q 32Gb 2-port Fibre Channel Host Bus Adapter"),
            vec![
                (Hba, "speed".into(), 32.0, Unit::Gbps),
                (Hba, "ports".into(), 2.0, Unit::Port)
            ]
        );
        assert_eq!(
            a("BCM 57504 10/25GbE 4p SFP28 HHHL 6 3"),
            vec![
                (Nic, "speed".into(), 25.0, Unit::Gbps),
                (Nic, "ports".into(), 4.0, Unit::Port)
            ]
        );
        assert_eq!(
            a("HPE SN1620E 32Gb 2p FC SecureHBA"),
            vec![
                (Hba, "speed".into(), 32.0, Unit::Gbps),
                (Hba, "ports".into(), 2.0, Unit::Port)
            ]
        );
        assert_eq!(
            a("HPE Gen11 2U Bezel Kit"),
            one(Rack, "height", 2.0, Unit::U)
        );
        let nic = |gbps, ports| {
            vec![
                (Nic, "speed".into(), gbps, Unit::Gbps),
                (Nic, "ports".into(), ports, Unit::Port),
            ]
        };
        assert_eq!(
            a("NVIDIA Ethernet 100Gb 2-port NVMe-oF Offload Adapter for HPE"),
            nic(100.0, 2.0),
            "NVMe-oF is a protocol: a NIC, not a 100 GB drive"
        );
        assert_eq!(
            a("NVIDIA Ethernet 10/25Gb 2-port SFP28 NVMe-oF Crypto Adapter for HPE"),
            nic(25.0, 2.0)
        );
        assert_eq!(
            a("HPE DL385 Gen10 Plus 12Gb NVMe 2-port Adapter"),
            vec![],
            "an NVMe adapter with no Ethernet: no drive capacity, no NIC speed"
        );
        assert_eq!(
            a("HPE USB 3.2 2-port Kit"),
            vec![],
            "ports with no link speed: not a NIC"
        );
        assert!(
            !a("2 High Up to 2x270 W CPU, 32x 128 GB DIMMs")
                .iter()
                .any(|x| x.3 == Unit::Count),
            "a heatsink table row: no processor count from `32x`"
        );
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

    /// Real DL320 Gen12 rows: a boot-drive line must cite the 480GB boot device, never an NVMe-oF NIC.
    #[test]
    fn boot_drive_line_never_cites_an_nvme_adapter() {
        use crate::index::{FileInfo, IndexReport, Library};
        use crate::matcher::{Verdict, match_lines};
        let mut rows = vec![];
        for line in [
            "NVIDIA Ethernet 100Gb 2-port NVMe-oF Offload Adapter for HPE R8M41A",
            "NVIDIA Ethernet 10/25Gb 2-port SFP28 NVMe-oF Crypto Adapter for HPE S2A69A",
            "HPE DL385 Gen10 Plus 12Gb NVMe 2-port Adapter P25527-B21",
            "HPE NS204i-u v2 480GB NVMe Hot Plug Boot Optimized Storage Device P78279-B21",
        ] {
            let (d, s) = line.rsplit_once(' ').unwrap();
            rows_in(&[d.into(), s.into()], "a.pdf", 1, "DL320 Gen12", &mut rows);
        }
        let report = IndexReport {
            files: 1,
            pages: 1,
            rows: rows.len(),
            unreadable_pages: vec![],
            ms: 0,
            reindexed: 1,
            file_info: vec![FileInfo {
                file: "a.pdf".into(),
                platform: "DL320 Gen12".into(),
                pages: 1,
                rows: rows.len(),
                error: None,
            }],
        };
        let lib = Library { rows, report };
        for (spec, want) in [
            ("Boot drive NVMe minimal 64 GB", "P78279-B21"),
            ("SSD minimal 20 GB", "P78279-B21"),
        ] {
            let m = match_lines(&crate::parse(spec), &lib, &[], 3);
            let Verdict::Meets { best, more } = &m.results[0].verdict else {
                panic!("{spec}: {:?}", m.results)
            };
            assert_eq!(best.sku, want, "{spec}");
            assert!(
                more.iter().all(|c| !c.description.contains("Adapter")),
                "{spec}: {more:?}"
            );
        }
    }
}
