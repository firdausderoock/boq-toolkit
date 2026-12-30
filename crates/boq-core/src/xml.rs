//! Minimal read-only XML DOM for inspecting OOXML parts.
//! ponytail: no DTD/CDATA/namespace resolution; prefixes are stripped. Enough for xlsx parts.

use std::collections::BTreeMap;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Node {
    pub name: String,
    pub attrs: BTreeMap<String, String>,
    pub children: Vec<Node>,
    pub text: String,
}

fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

pub fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';') else { break };
        let ent = &rest[1..end];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") => u32::from_str_radix(&ent[2..], 16)
                .ok()
                .and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn parse_attrs(s: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let mut rest = s;
    while let Some(eq) = rest.find('=') {
        let key = rest[..eq].trim();
        let after = rest[eq + 1..].trim_start();
        let Some(q) = after.chars().next() else { break };
        let Some(close) = after[1..].find(q) else {
            break;
        };
        // xmlns declarations are noise for structural comparison
        if !key.starts_with("xmlns") {
            map.insert(key.to_string(), unescape(&after[1..1 + close]));
        }
        rest = &after[close + 2..];
    }
    map
}

/// Parse a document; returns a synthetic root whose children are the top-level elements.
pub fn parse(src: &str) -> Node {
    let mut stack = vec![Node::default()];
    let mut rest = src;
    while let Some(lt) = rest.find('<') {
        let text = &rest[..lt];
        if !text.trim().is_empty()
            && let Some(top) = stack.last_mut()
        {
            top.text.push_str(&unescape(text));
        }
        rest = &rest[lt..];
        let (tag_end, skip) = if rest.starts_with("<!--") {
            (rest.find("-->").map(|i| i + 3), true)
        } else if rest.starts_with("<?") || rest.starts_with("<!") {
            (rest.find('>').map(|i| i + 1), true)
        } else {
            (rest.find('>').map(|i| i + 1), false)
        };
        let Some(end) = tag_end else { break };
        let tag = &rest[1..end - 1];
        rest = &rest[end..];
        if skip {
            continue;
        }
        if let Some(_closing) = tag.strip_prefix('/') {
            if stack.len() > 1 {
                let node = stack.pop().unwrap_or_default();
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(node);
                }
            }
            continue;
        }
        let self_closing = tag.ends_with('/');
        let tag = tag.trim_end_matches('/');
        let (name, attrs) = match tag.find(char::is_whitespace) {
            Some(i) => (&tag[..i], parse_attrs(&tag[i..])),
            None => (tag, BTreeMap::new()),
        };
        let node = Node {
            name: local(name).to_string(),
            attrs,
            ..Node::default()
        };
        if self_closing {
            if let Some(parent) = stack.last_mut() {
                parent.children.push(node);
            }
        } else {
            stack.push(node);
        }
    }
    while stack.len() > 1 {
        let node = stack.pop().unwrap_or_default();
        if let Some(parent) = stack.last_mut() {
            parent.children.push(node);
        }
    }
    stack.pop().unwrap_or_default()
}

impl Node {
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .get(key)
            .or_else(|| {
                self.attrs
                    .iter()
                    .find(|(k, _)| local(k) == key)
                    .map(|(_, v)| v)
            })
            .map(String::as_str)
    }

    pub fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }

    pub fn kids<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.children.iter().filter(move |c| c.name == name)
    }

    /// Depth-first search for all descendants with `name`.
    pub fn find_all<'a>(&'a self, name: &str, out: &mut Vec<&'a Node>) {
        for c in &self.children {
            if c.name == name {
                out.push(c);
            }
            c.find_all(name, out);
        }
    }

    pub fn all(&self, name: &str) -> Vec<&Node> {
        let mut v = Vec::new();
        self.find_all(name, &mut v);
        v
    }

    /// Concatenated text of this node and all descendants.
    pub fn deep_text(&self) -> String {
        let mut s = self.text.clone();
        for c in &self.children {
            s.push_str(&c.deep_text());
        }
        s
    }

    /// Stable canonical string: attrs sorted, volatile revision/ext attrs dropped.
    pub fn canon(&self, ignore: &[&str]) -> String {
        let mut s = format!("<{}", self.name);
        for (k, v) in &self.attrs {
            let lk = local(k);
            let volatile = k.starts_with("xr")
                || k.starts_with("x14ac:")
                || k.starts_with("mc:")
                || ignore.contains(&lk);
            if !volatile {
                // decimals: writers differ in float repr (`-9.99E-2` vs `-0.0999`); 12 sig digits
                let v = match v.parse::<f64>() {
                    Ok(f) if v.contains('.') => format!("{f:.11e}"),
                    _ => v.clone(),
                };
                s.push_str(&format!(" {lk}=\"{v}\""));
            }
        }
        s.push('>');
        s.push_str(self.text.trim());
        for c in &self.children {
            s.push_str(&c.canon(ignore));
        }
        s.push_str("</>");
        s
    }

    /// Like `canon` but children sorted: for style records where child order is not semantic.
    pub fn canon_sorted(&self, ignore: &[&str]) -> String {
        let mut kids: Vec<String> = self
            .children
            .iter()
            .map(|c| c.canon_sorted(ignore))
            .collect();
        kids.sort();
        let head = Node {
            children: Vec::new(),
            ..self.clone()
        }
        .canon(ignore);
        let head = head.strip_suffix("</>").unwrap_or(&head);
        format!("{head}{}</>", kids.concat())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nested_prefixed_and_escaped() {
        let doc = parse(
            r#"<?xml version="1.0"?><x:a xmlns:x="u" k='1' j="a&amp;b"><!-- c --><b/><c>t&lt;1&#x41;</c></x:a>"#,
        );
        let a = &doc.children[0];
        assert_eq!(a.name, "a");
        assert_eq!(a.attr("j"), Some("a&b"));
        assert_eq!(a.children.len(), 2);
        assert_eq!(a.child("c").map(|c| c.text.as_str()), Some("t<1A"));
        assert_eq!(a.canon(&[]), r#"<a j="a&b" k="1"><b></><c>t<1A</></>"#);
    }
}
