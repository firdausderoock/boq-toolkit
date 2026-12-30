use super::write::{Edits, Tag, elements, part};
use crate::xlsx_inspect::{rels_path, resolve};
use anyhow::{Context, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek};
use zip::ZipArchive;

pub(super) type Parts = BTreeMap<String, Option<Vec<u8>>>;
const TYPES: &str = "[Content_Types].xml";

fn internal_target<'a>(tag: &'a Tag, kind: &str) -> Option<&'a str> {
    (tag.local() == "Relationship"
        && tag.attr("Type")?.rsplit('/').next()? == kind
        && tag.attr("TargetMode") != Some("External"))
    .then(|| tag.attr("Target"))?
}

pub(super) fn remove<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    sheet: &str,
    parts: &mut Parts,
) -> Result<bool> {
    let sheet_rels = rels_path(sheet);
    if zip.index_for_name(&sheet_rels).is_none() {
        return Ok(false);
    }
    let mut media = BTreeSet::new();
    let mut changed = false;
    for target in elements(&part(zip, &sheet_rels)?)?
        .iter()
        .filter_map(|t| internal_target(t, "drawing"))
    {
        let drawing = resolve(sheet, target);
        let xml = part(zip, &drawing)?;
        let tags = elements(&xml)?;
        let mut spans = Vec::new();
        let mut edits = Edits::default();
        for pic in tags.iter().filter(|t| t.local() == "pic") {
            let parent = &tags[pic.parent.context("picture missing parent")?];
            let cut = match parent.local() {
                "twoCellAnchor" | "oneCellAnchor" | "absoluteAnchor" => parent,
                _ => pic,
            };
            if !spans
                .iter()
                .any(|s: &std::ops::Range<_>| s.contains(&cut.start))
            {
                spans.push(cut.start..cut.end);
                edits.put(cut.start..cut.end, String::new());
            }
        }
        if spans.is_empty() {
            continue;
        }
        let ids = |removed: bool| -> BTreeSet<&str> {
            tags.iter()
                .filter(|t| spans.iter().any(|s| s.contains(&t.start)) == removed)
                .flat_map(|t| &t.attrs)
                .filter(|(k, _)| matches!(k.rsplit_once(':'), Some((_, "id" | "embed" | "link"))))
                .map(|(_, v)| v.as_str())
                .collect()
        };
        let (removed, kept) = (ids(true), ids(false));
        let rels = rels_path(&drawing);
        if zip.index_for_name(&rels).is_some() {
            let xml = part(zip, &rels)?;
            let mut edits = Edits::default();
            let mut remaining = 0;
            for r in elements(&xml)?
                .iter()
                .filter(|t| t.local() == "Relationship")
            {
                let id = r.attr("Id").context("relationship missing Id")?;
                if removed.contains(id) && !kept.contains(id) {
                    edits.put(r.start..r.end, String::new());
                    if let Some(target) = internal_target(r, "image") {
                        media.insert(resolve(&drawing, target));
                    }
                } else {
                    remaining += 1;
                }
            }
            parts.insert(
                rels,
                if remaining == 0 {
                    None
                } else {
                    Some(edits.apply(&xml)?.into_bytes())
                },
            );
        }
        parts.insert(drawing, Some(edits.apply(&xml)?.into_bytes()));
        changed = true;
    }
    drop_media(zip, parts, media)?;
    Ok(changed)
}

fn drop_media<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    parts: &mut Parts,
    mut media: BTreeSet<String>,
) -> Result<()> {
    if media.is_empty() {
        return Ok(());
    }
    let names: Vec<_> = zip.file_names().map(str::to_owned).collect();
    for name in names.iter().filter(|n| n.ends_with(".rels")) {
        let owner = if name == "_rels/.rels" {
            String::new()
        } else if let Some((dir, file)) = name.rsplit_once("/_rels/") {
            format!("{dir}/{}", file.trim_end_matches(".rels"))
        } else {
            continue;
        };
        let xml = match parts.get(name) {
            Some(None) => continue,
            Some(Some(bytes)) => std::str::from_utf8(bytes)?.to_owned(),
            None => part(zip, name)?,
        };
        for r in elements(&xml)?
            .iter()
            .filter_map(|t| internal_target(t, "image"))
        {
            media.remove(&resolve(&owner, r));
        }
    }
    let xml = part(zip, TYPES)?;
    let mut edits = Edits::default();
    for t in elements(&xml)? {
        let unused = match t.local() {
            "Override" => t
                .attr("PartName")
                .is_some_and(|p| media.contains(p.trim_start_matches('/'))),
            "Default" => t.attr("Extension").is_some_and(|ext| {
                let matches = |n: &str| {
                    n.rsplit_once('.')
                        .is_some_and(|(_, e)| e.eq_ignore_ascii_case(ext))
                };
                media.iter().any(|n| matches(n))
                    && !names.iter().any(|n| matches(n) && !media.contains(n))
            }),
            _ => false,
        };
        if unused {
            edits.put(t.start..t.end, String::new());
        }
    }
    parts.extend(
        media
            .into_iter()
            .filter(|n| zip.index_for_name(n).is_some())
            .map(|n| (n, None)),
    );
    parts.insert(TYPES.to_owned(), Some(edits.apply(&xml)?.into_bytes()));
    Ok(())
}
