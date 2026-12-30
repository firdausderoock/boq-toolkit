//! OOXML edits by byte span; untouched XML and ZIP member data stay intact.
use anyhow::{Context, Result, ensure};
use quick_xml::{Reader, XmlVersion, events::Event};
use std::collections::BTreeMap;
use std::io::{Cursor, Read, Seek, Write};
use std::ops::Range;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

#[derive(Debug)]
pub(super) struct Tag {
    pub start: usize,
    pub open_end: usize,
    pub close: usize,
    pub end: usize,
    pub parent: Option<usize>,
    pub name: String,
    pub attrs: Vec<(String, String)>,
}

impl Tag {
    pub fn local(&self) -> &str {
        self.name.rsplit(':').next().unwrap_or(&self.name)
    }

    pub fn qualify(&self, local: &str) -> String {
        self.name
            .rsplit_once(':')
            .map_or_else(|| local.into(), |(p, _)| format!("{p}:{local}"))
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn opening(&self, name: &str, changes: &[(&str, Option<&str>)]) -> String {
        let mut s = format!("<{name}");
        for (k, v) in &self.attrs {
            match changes.iter().find(|(key, _)| key == k) {
                Some((_, Some(v))) => attr(&mut s, k, v),
                Some((_, None)) => {}
                None => attr(&mut s, k, v),
            }
        }
        for (k, v) in changes {
            if let Some(v) = v
                && self.attr(k).is_none()
            {
                attr(&mut s, k, v);
            }
        }
        s
    }
}

pub(super) fn elements(src: &str) -> Result<Vec<Tag>> {
    let mut reader = Reader::from_str(src);
    reader.config_mut().enable_all_checks(true);
    let mut tags: Vec<Tag> = Vec::new();
    let mut stack = Vec::<usize>::new();
    loop {
        let start = reader.buffer_position() as usize;
        let event = reader.read_event()?;
        let end = reader.buffer_position() as usize;
        match event {
            Event::Start(ref el) | Event::Empty(ref el) => {
                let attrs = el
                    .attributes()
                    .map(|a| -> Result<_> {
                        let a = a?;
                        Ok((
                            a.key.as_ref().to_owned(),
                            a.normalized_value(XmlVersion::Explicit1_0)?.into_owned(),
                        ))
                    })
                    .collect::<Result<_>>()?;
                let parent = stack.last().copied();
                if matches!(event, Event::Start(_)) {
                    stack.push(tags.len());
                }
                tags.push(Tag {
                    start,
                    open_end: end,
                    close: end,
                    end,
                    parent,
                    name: el.name().as_ref().into(),
                    attrs,
                });
            }
            Event::End(_) => {
                let tag = &mut tags[stack.pop().context("unmatched XML close tag")?];
                tag.close = start;
                tag.end = end;
            }
            Event::DocType(_) => anyhow::bail!("DOCTYPE not allowed in OOXML"),
            Event::Eof => break,
            _ => {}
        }
    }
    ensure!(stack.is_empty(), "unclosed XML element");
    Ok(tags)
}

#[derive(Default)]
pub(super) struct Edits(Vec<(Range<usize>, String)>);

impl Edits {
    pub fn put(&mut self, span: Range<usize>, replacement: String) {
        self.0.push((span, replacement));
    }

    pub fn set_attr(&mut self, tag: &Tag, name: &str, value: &str) {
        if tag.attr(name) != Some(value) {
            let mut opening = tag.opening(&tag.name, &[(name, Some(value))]);
            opening.push_str(if tag.open_end == tag.end { "/>" } else { ">" });
            self.put(tag.start..tag.open_end, opening);
        }
    }

    pub fn apply(mut self, src: &str) -> Result<String> {
        self.0.sort_by_key(|(span, _)| (span.start, span.end));
        let mut out = String::with_capacity(src.len());
        let mut pos = 0;
        for (span, replacement) in self.0 {
            out.push_str(
                src.get(pos..span.start)
                    .context("overlapping XML patches")?,
            );
            out.push_str(&replacement);
            pos = span.end;
        }
        out.push_str(src.get(pos..).context("invalid XML patch span")?);
        Ok(out)
    }
}

pub(super) fn escaped(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\r' => out.push_str("&#13;"),
            _ => out.push(c),
        }
    }
    out
}

pub(super) fn attr(s: &mut String, k: &str, v: &str) {
    use std::fmt::Write as _;
    let v = escaped(v).replace('\n', "&#10;").replace('\t', "&#9;");
    let _ = write!(s, " {k}=\"{v}\"");
}

pub(super) fn part<R: Read + Seek>(zip: &mut ZipArchive<R>, name: &str) -> Result<String> {
    let mut file = zip
        .by_name(name)
        .with_context(|| format!("missing ZIP part {name}"))?;
    let mut xml = String::new();
    file.read_to_string(&mut xml)?;
    Ok(xml)
}

/// Rebuild the ZIP: `Some` replaces or adds a part, `None` drops it; every other member is a raw copy.
pub(super) fn repack<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    mut parts: BTreeMap<String, Option<Vec<u8>>>,
) -> Result<Vec<u8>> {
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..zip.len() {
        let member = zip.by_index_raw(i)?;
        match parts.remove(member.name()) {
            Some(None) => {}
            Some(Some(bytes)) => {
                let options = SimpleFileOptions::default().compression_method(member.compression());
                out.start_file(member.name(), options)?;
                out.write_all(&bytes)?;
            }
            None => out.raw_copy_file(member)?,
        }
    }
    for (name, bytes) in parts {
        let bytes = bytes.with_context(|| format!("cannot drop missing ZIP part {name}"))?;
        out.start_file(name, SimpleFileOptions::default())?;
        out.write_all(&bytes)?;
    }
    Ok(out.finish()?.into_inner())
}

#[cfg(test)]
#[path = "write_tests.rs"]
mod tests;
