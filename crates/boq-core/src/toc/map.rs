use super::Template;
use crate::detect::Item;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Comply,
    Unverified,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mapping {
    pub nodes: Option<u32>,
    pub requirements: Vec<MapRequirement>,
}

/// `status` is private: no source always reads and serializes as Unverified.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "Raw", into = "Raw")]
pub struct MapRequirement {
    pub row: u32,
    pub no: String,
    pub komponen: String,
    /// 1-based numbers in the final BoQ.
    pub boq_items: Vec<u32>,
    pub url: Option<String>,
    pub text: Option<String>,
    status: Status,
    /// Keyword hint only; never evidence.
    pub suggested: Vec<u32>,
}

#[derive(Serialize, Deserialize)]
struct Raw {
    row: u32,
    no: String,
    komponen: String,
    boq_items: Vec<u32>,
    url: Option<String>,
    text: Option<String>,
    status: Status,
    suggested: Vec<u32>,
}

impl From<Raw> for MapRequirement {
    fn from(r: Raw) -> Self {
        Self {
            row: r.row,
            no: r.no,
            komponen: r.komponen,
            boq_items: r.boq_items,
            url: r.url,
            text: r.text,
            status: r.status,
            suggested: r.suggested,
        }
    }
}

impl From<MapRequirement> for Raw {
    fn from(r: MapRequirement) -> Self {
        let status = r.status();
        Self {
            row: r.row,
            no: r.no,
            komponen: r.komponen,
            boq_items: r.boq_items,
            url: r.url,
            text: r.text,
            status,
            suggested: r.suggested,
        }
    }
}

impl MapRequirement {
    pub fn has_source(&self) -> bool {
        let set = |s: &Option<String>| s.as_deref().is_some_and(|s| !s.trim().is_empty());
        !self.boq_items.is_empty() || set(&self.url) || set(&self.text)
    }

    pub fn status(&self) -> Status {
        if self.has_source() {
            self.status
        } else {
            Status::Unverified
        }
    }

    pub fn set_status(&mut self, status: Status) {
        self.status = status;
    }
}

/// Komponen words, then item words. First rule wins. ponytail: plain table; add rules as templates need them.
const RULES: &[(&[&str], &[&str])] = &[
    (
        &["fc", "fibre channel", "fiber channel", "hba"],
        &["hba", "fibre channel", "fc"],
    ),
    (&["gpu"], &["gpu", "nvidia"]),
    (
        &["processor", "prosesor", "cpu"],
        &["processor", "cpu", "xeon", "epyc"],
    ),
    (
        &["memory", "memori", "ram"],
        &["dimm", "memory", "ddr4", "ddr5"],
    ),
    (
        &["storage", "penyimpanan", "drive", "disk", "boot", "tier"],
        &["ssd", "nvme", "drive", "hdd"],
    ),
    (
        &["power supply", "psu", "catu daya"],
        &["power supply", "psu"],
    ),
    (
        &["garansi", "warranty", "support"],
        &["care pack", "tech care", "foundation care"],
    ),
    (&["management"], &["ilo"]),
    (
        &["network", "jaringan", "ethernet", "nic"],
        &["nic", "adapter", "ethernet"],
    ),
    (
        &["rail", "kelengkapan", "cable", "kabel"],
        &["rail", "cable", "kit"],
    ),
];

fn has(text: &str, word: &str) -> bool {
    let text = format!(
        " {} ",
        text.to_lowercase()
            .replace(|c: char| !c.is_alphanumeric(), " ")
    );
    text.contains(&format!(" {word} "))
}

fn item_hit(rule: usize, item: &Item) -> bool {
    let words = RULES[rule].1;
    let desc = &item.description;
    let care = rule == 6 && item.part_no.starts_with('H') && has(desc, "care");
    let kit = rule == 9 && has(desc, "kit") && (0..9).any(|r| item_hit(r, item));
    care || !kit && words.iter().any(|w| has(desc, w))
}

pub fn suggest(komponen: &str, spec: &str, items: &[Item]) -> Vec<u32> {
    let rule = |text| {
        RULES
            .iter()
            .position(|(words, _)| words.iter().any(|w| has(text, w)))
    };
    let Some(rule) = rule(komponen).or_else(|| rule(spec)) else {
        return Vec::new();
    };
    items
        .iter()
        .enumerate()
        .filter(|(_, i)| item_hit(rule, i))
        .map(|(n, _)| n as u32 + 1)
        .collect()
}

impl Mapping {
    /// Fresh suggestions; old choices win where row + komponen still match.
    pub fn init(
        template: &Template,
        items: &[Item],
        nodes: Option<u32>,
        old: Option<Self>,
    ) -> Self {
        let old = old.unwrap_or(Self {
            nodes: None,
            requirements: Vec::new(),
        });
        let requirements = template
            .requirements
            .iter()
            .map(|r| {
                let suggested = suggest(&r.komponen, &r.spec, items);
                let same = |m: &&MapRequirement| m.row == r.row && m.komponen == r.komponen;
                match old.requirements.iter().find(same) {
                    Some(m) => MapRequirement {
                        no: r.no.clone(),
                        suggested,
                        ..m.clone()
                    },
                    None => MapRequirement {
                        row: r.row,
                        no: r.no.clone(),
                        komponen: r.komponen.clone(),
                        boq_items: Vec::new(),
                        url: None,
                        text: None,
                        status: Status::Unverified,
                        suggested,
                    },
                }
            })
            .collect();
        Self {
            nodes: old.nodes.or(nodes),
            requirements,
        }
    }

    pub fn load(path: &Path) -> Result<Self> {
        let bytes =
            std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
        serde_json::from_slice(&bytes)
            .with_context(|| format!("invalid mapping {}", path.display()))
    }

    /// Temp file then rename: a failed write leaves the old mapping intact.
    pub fn save(&self, path: &Path) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(self)?;
        let mut name = path.as_os_str().to_owned();
        name.push(".tmp");
        let tmp = Path::new(&name);
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(tmp)
            .with_context(|| format!("cannot create {}", tmp.display()))?;
        let written = file.write_all(&bytes).and_then(|()| file.sync_all());
        drop(file);
        let result = written.and_then(|()| std::fs::rename(tmp, path));
        if result.is_err() {
            let _ = std::fs::remove_file(tmp);
        }
        result.with_context(|| format!("cannot save {}", path.display()))
    }
}
