//! Just enough of a book's style sheet to make up for what the engine does not read (`display:block` on a piece of
//! text, `list-style:none`): see `ENGINE-WORKAROUNDS.md`. The engine still gets the whole sheet; this only answers
//! "what does the book say about this element?".
//!
//! Selectors read: tag, `.class`, `#id` and their compounds, joined by descendant or `>`. Any other (pseudo-classes,
//! attributes, siblings) is skipped, and so is everything inside an at-rule block: when in doubt nothing changes.

use crate::markup::attr;

/// An element as a selector sees it.
#[derive(Clone, Debug, Default)]
pub struct Element {
    pub name: String,
    pub classes: Vec<String>,
    pub id: String,
    pub style: String,
}

impl Element {
    pub fn new(name: &str, attrs: &[(String, String)]) -> Element {
        Element {
            name: name.to_owned(),
            classes: attr(attrs, "class").unwrap_or("").split_whitespace().map(str::to_owned).collect(),
            id: attr(attrs, "id").unwrap_or("").to_owned(),
            style: attr(attrs, "style").unwrap_or("").to_owned(),
        }
    }
}

#[derive(Debug, Default)]
struct Compound {
    name: Option<String>,
    classes: Vec<String>,
    id: Option<String>,
    /// Joined to the compound before it by `>`.
    child: bool,
}

impl Compound {
    fn matches(&self, e: &Element) -> bool {
        self.name.as_ref().is_none_or(|n| *n == e.name) && self.id.as_ref().is_none_or(|i| *i == e.id) && self.classes.iter().all(|c| e.classes.contains(c))
    }
}

#[derive(Debug)]
struct Rule {
    selector: Vec<Compound>,
    /// (ids, classes, tags)
    weight: (usize, usize, usize),
    /// (property, value, `!important`)
    declarations: Vec<(String, String, bool)>,
}

#[derive(Debug, Default)]
pub struct Sheet {
    rules: Vec<Rule>,
}

fn without_comments(css: &str) -> String {
    let mut out = String::new();
    let mut rest = css;
    while let Some(open) = rest.find("/*") {
        out.push_str(&rest[..open]);
        out.push(' ');
        rest = rest[open + 2..].find("*/").map_or("", |close| &rest[open + 2 + close + 2..]);
    }
    out.push_str(rest);
    out
}

fn declarations(block: &str) -> Vec<(String, String, bool)> {
    block
        .split(';')
        .filter_map(|d| {
            let (property, value) = d.split_once(':')?;
            let value = value.trim().to_ascii_lowercase();
            let (value, important) = match value.split_once('!') {
                Some((v, mark)) if mark.trim() == "important" => (v.trim().to_owned(), true),
                _ => (value, false),
            };
            Some((property.trim().to_ascii_lowercase(), value, important))
        })
        .collect()
}

fn selector(text: &str) -> Option<Vec<Compound>> {
    let spaced = text.replace('>', " > ");
    let mut out: Vec<Compound> = Vec::new();
    let mut child = false;
    for part in spaced.split_whitespace() {
        if part == ">" {
            if child || out.is_empty() {
                return None;
            }
            child = true;
            continue;
        }
        if !part.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '#' | '-' | '_' | '*')) {
            return None;
        }
        let mut compound = Compound { child, ..Compound::default() };
        child = false;
        let cut = part.find(['.', '#']).unwrap_or(part.len());
        match &part[..cut] {
            "" | "*" => {}
            name if !name.contains('*') => compound.name = Some(name.to_ascii_lowercase()),
            _ => return None,
        }
        let mut rest = &part[cut..];
        while !rest.is_empty() {
            let end = rest[1..].find(['.', '#']).map_or(rest.len(), |i| i + 1);
            let word = rest[1..end].to_owned();
            if word.is_empty() || word.contains('*') {
                return None;
            }
            if rest.starts_with('.') { compound.classes.push(word) } else { compound.id = Some(word) }
            rest = &rest[end..];
        }
        out.push(compound);
    }
    (!out.is_empty() && !child).then_some(out)
}

fn matches(selector: &[Compound], path: &[Element]) -> bool {
    let (Some((last, before)), Some((e, ancestors))) = (selector.split_last(), path.split_last()) else { return false };
    if !last.matches(e) {
        return false;
    }
    if before.is_empty() {
        return true;
    }
    if last.child { matches(before, ancestors) } else { (1..=ancestors.len()).rev().any(|n| matches(before, &ancestors[..n])) }
}

impl Sheet {
    pub fn parse(css: &str) -> Sheet {
        let css = without_comments(css);
        let mut sheet = Sheet::default();
        // what stands before the next `{`, and how deep we are inside an at-rule
        let (mut head, mut block, mut depth, mut skipping) = (String::new(), String::new(), 0usize, false);
        for c in css.chars() {
            match c {
                '{' => {
                    if depth == 0 {
                        skipping = head.trim_start().starts_with('@');
                    }
                    depth += 1;
                }
                '}' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        if !skipping {
                            let found = declarations(&block);
                            for one in head.split(',') {
                                if let Some(selector) = selector(one) {
                                    let weight = selector.iter().fold((0, 0, 0), |w, c| (w.0 + usize::from(c.id.is_some()), w.1 + c.classes.len(), w.2 + usize::from(c.name.is_some())));
                                    sheet.rules.push(Rule { selector, weight, declarations: found.clone() });
                                }
                            }
                        }
                        head.clear();
                        block.clear();
                    }
                }
                // `@charset "utf-8";` and `@import` end here, with no block
                ';' if depth == 0 => head.clear(),
                _ if depth == 0 => head.push(c),
                _ => block.push(c),
            }
        }
        sheet
    }

    /// The value one of `properties` ends up with for the last element of `path` (its ancestors before it): the
    /// element's own style, else the heaviest rule, else the latest one. Lower case, `!important` taken off.
    pub fn value(&self, path: &[Element], properties: &[&str]) -> Option<String> {
        let wanted = |p: &str| properties.contains(&p);
        let mut best: Option<((bool, bool, (usize, usize, usize), usize), String)> = None;
        let mut offer = |rank, value: &str| {
            if best.as_ref().is_none_or(|(r, _)| rank >= *r) {
                best = Some((rank, value.to_owned()));
            }
        };
        for (order, rule) in self.rules.iter().enumerate() {
            if rule.declarations.iter().any(|d| wanted(&d.0)) && matches(&rule.selector, path) {
                for (_, value, important) in rule.declarations.iter().filter(|d| wanted(&d.0)) {
                    offer((*important, false, rule.weight, order), value);
                }
            }
        }
        for (_, value, important) in declarations(&path.last()?.style).iter().filter(|d| wanted(&d.0)) {
            offer((*important, true, (0, 0, 0), usize::MAX), value);
        }
        best.map(|(_, value)| value)
    }
}
