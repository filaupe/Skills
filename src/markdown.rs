use percent_encoding::percent_decode_str;
use pulldown_cmark::{CowStr, Event, HeadingLevel, LinkType, Options, Parser, Tag, TagEnd};
use serde::{Deserialize, Serialize};
use serde_yaml_ng::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const START: &str = "<!-- doc-atlas:index -->";
pub const END: &str = "<!-- /doc-atlas:index -->";
pub const HEADER: &str = "| Assunto | Quando consultar | Documento / seção |";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Heading {
    pub title: String,
    pub anchor: String,
    pub level: u8,
    pub line: usize,
    pub end_line: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Link {
    pub target: String,
    pub line: usize,
    pub image: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Document {
    pub chars: usize,
    pub metadata: BTreeMap<String, Value>,
    pub problems: Vec<String>,
    pub headings: Vec<Heading>,
    pub anchors: BTreeSet<String>,
    pub links: Vec<Link>,
    #[serde(default)]
    pub code_mentions: Vec<(usize, String)>,
    pub index: Option<Result<Vec<Link>, String>>,
}

pub fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_HEADING_ATTRIBUTES | Options::ENABLE_STRIKETHROUGH
}

fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn slug(title: &str) -> String {
    title
        .trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| {
            if c.is_whitespace() {
                Some('-')
            } else if c.is_alphanumeric() || c == '_' || c == '-' {
                Some(c)
            } else {
                None
            }
        })
        .collect()
}

pub(crate) fn frontmatter(text: &str) -> (usize, BTreeMap<String, Value>, Vec<String>) {
    let mut lines = text.split_inclusive('\n');
    let Some(first) = lines.next() else {
        return (0, BTreeMap::new(), vec![]);
    };
    if first.trim_end_matches(['\r', '\n']) != "---" {
        return (0, BTreeMap::new(), vec![]);
    }
    let mut offset = first.len();
    for line in lines {
        if line.trim_end_matches(['\r', '\n']) == "---" {
            let yaml = &text[first.len()..offset];
            let end = offset + line.len();
            return match serde_yaml_ng::from_str::<BTreeMap<String, Value>>(yaml) {
                Ok(map) => (end, map, vec![]),
                Err(_) if yaml.trim().is_empty() => (end, BTreeMap::new(), vec![]),
                Err(_) => (
                    end,
                    BTreeMap::new(),
                    vec!["invalid or duplicate YAML front matter".into()],
                ),
            };
        }
        offset += line.len();
    }
    (
        0,
        BTreeMap::new(),
        vec!["unclosed YAML front matter".into()],
    )
}

fn line_starts(text: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .collect()
}

fn line_number(starts: &[usize], offset: usize) -> usize {
    starts.partition_point(|&i| i <= offset)
}

fn explicit_html_anchors(html: &str) -> Vec<String> {
    // Common explicit HTML anchors; deliberately not a general HTML parser.
    let mut result = Vec::new();
    for piece in html.split('<').skip(1) {
        let tag = piece.split_once('>').map_or(piece, |(tag, _)| tag);
        let name = tag
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if name != "a" && !["h1", "h2", "h3", "h4", "h5", "h6"].contains(&name.as_str()) {
            continue;
        }
        for key in [" id=", " name="] {
            if let Some((_, rest)) = tag.split_once(key) {
                let mut chars = rest.chars();
                if let Some(quote @ ('\'' | '"')) = chars.next() {
                    if let Some((id, _)) = chars.as_str().split_once(quote) {
                        result.push(id.to_owned());
                    }
                }
            }
        }
    }
    result
}

pub(crate) fn cells(row: &str) -> Option<Vec<String>> {
    let row = row.trim().strip_prefix('|')?.strip_suffix('|')?;
    let mut result = vec![String::new()];
    let mut escaped = false;
    for c in row.chars() {
        if c == '|' && !escaped {
            result.push(String::new());
        } else {
            result.last_mut()?.push(c);
        }
        escaped = c == '\\' && !escaped;
    }
    Some(result)
}

fn link_target(link_type: LinkType, dest_url: CowStr<'_>) -> String {
    if link_type == LinkType::Email {
        format!("mailto:{dest_url}")
    } else {
        dest_url.into_string()
    }
}

fn managed_table(text: &str, markers: &[(bool, usize)]) -> Option<Result<Vec<Link>, String>> {
    if markers.is_empty() {
        return None;
    }
    if markers.len() != 2 || !markers[0].0 || markers[1].0 || markers[0].1 >= markers[1].1 {
        return Some(Err(
            "expected exactly one complete doc-atlas:index block".into()
        ));
    }
    let lines: Vec<&str> = text.lines().collect();
    let rows = lines.get(markers[0].1..markers[1].1 - 1).unwrap_or(&[]);
    let mut nonempty = rows
        .iter()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty());
    let Some((_, header)) = nonempty.next() else {
        return Some(Err("missing index table".into()));
    };
    if header.trim() != HEADER
        && header.trim() != "| Topic | When to consult | Document / section |"
    {
        return Some(Err("invalid index table header".into()));
    }
    let Some((_, separator)) = nonempty.next() else {
        return Some(Err("missing table separator".into()));
    };
    if !cells(separator).is_some_and(|cells| {
        cells.len() == 3
            && cells.iter().all(|cell| {
                let value = cell.trim().trim_matches(':');
                !value.is_empty() && value.chars().all(|c| c == '-')
            })
    }) {
        return Some(Err("invalid table separator".into()));
    }
    let mut links = Vec::new();
    for (i, row) in nonempty {
        let Some(cells) = cells(row) else {
            return Some(Err("malformed index row".into()));
        };
        if cells.len() != 3 || cells.iter().any(|c| c.trim().is_empty()) {
            return Some(Err("index row must contain three non-empty cells".into()));
        }
        let targets: Vec<String> = Parser::new_ext(cells[2].trim(), options())
            .filter_map(|event| match event {
                Event::Start(Tag::Link {
                    link_type,
                    dest_url,
                    ..
                }) => Some(link_target(link_type, dest_url)),
                _ => None,
            })
            .collect();
        if targets.len() != 1 {
            return Some(Err(format!(
                "index row {} must contain one local document link",
                markers[0].1 + i + 1
            )));
        }
        links.push(Link {
            target: targets[0].clone(),
            line: markers[0].1 + i + 1,
            image: false,
        });
    }
    Some(Ok(links))
}

pub fn parse(text: &str) -> Document {
    let (body_offset, metadata, problems) = frontmatter(text);
    let starts = line_starts(text);
    let line_count = text.lines().count();
    let mut headings = Vec::<Heading>::new();
    let mut anchors = BTreeSet::new();
    let mut links = Vec::new();
    let mut markers = Vec::new();
    let mut code_mentions = Vec::new();
    let mut current = None::<(u8, Option<String>, usize, String)>;
    let mut used = BTreeSet::new();
    for (event, range) in Parser::new_ext(&text[body_offset..], options()).into_offset_iter() {
        let line = line_number(&starts, body_offset + range.start);
        match event {
            Event::Start(Tag::Heading { level, id, .. }) => {
                current = Some((
                    heading_level(level),
                    id.map(|x| x.into_string()),
                    line,
                    String::new(),
                ));
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some((level, id, line, title)) = current.take() {
                    let base = id.unwrap_or_else(|| slug(&title));
                    let mut candidate = base.clone();
                    let mut n = 1;
                    while used.contains(&candidate) {
                        candidate = format!("{base}-{n}");
                        n += 1;
                    }
                    used.insert(candidate.clone());
                    anchors.insert(candidate.clone());
                    headings.push(Heading {
                        title,
                        anchor: candidate,
                        level,
                        line,
                        end_line: line_count,
                    });
                }
            }
            Event::Code(s) => {
                if code_mentions.len() < 1000
                    && s.chars().count() <= 160
                    && !s.chars().any(char::is_control)
                {
                    code_mentions.push((line, s.to_string()));
                }
                if let Some((_, _, _, title)) = &mut current {
                    title.push_str(&s);
                }
            }
            Event::Text(s) => {
                if let Some((_, _, _, title)) = &mut current {
                    title.push_str(&s);
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if let Some((_, _, _, title)) = &mut current {
                    title.push(' ');
                }
            }
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                ..
            }) => links.push(Link {
                target: link_target(link_type, dest_url),
                line,
                image: false,
            }),
            Event::Start(Tag::Image { dest_url, .. }) => links.push(Link {
                target: dest_url.into_string(),
                line,
                image: true,
            }),
            Event::Html(s) | Event::InlineHtml(s) => {
                if s.trim() == START || s.trim() == END {
                    markers.push((s.trim() == START, line));
                } else {
                    anchors.extend(explicit_html_anchors(&s));
                }
            }
            _ => (),
        }
    }
    // The first next same-or-higher-level heading closes the section.
    let mut stack: Vec<usize> = Vec::new();
    for i in 0..headings.len() {
        while stack
            .last()
            .is_some_and(|&j| headings[j].level >= headings[i].level)
        {
            let j = stack.pop().expect("nonempty heading stack");
            headings[j].end_line = headings[i].line.saturating_sub(1);
        }
        stack.push(i);
    }
    let index = managed_table(text, &markers);
    Document {
        chars: text.chars().count(),
        metadata,
        problems,
        headings,
        anchors,
        links,
        code_mentions,
        index,
    }
}

#[derive(Debug)]
pub enum Target {
    External,
    Local { path: PathBuf, anchor: String },
}

pub fn resolve(source: &Path, raw: &str) -> Result<Target, String> {
    resolve_path(source, raw, false)
}

pub(crate) fn resolve_trusted_link(source: &Path, raw: &str) -> Result<Target, String> {
    resolve_path(source, raw, true)
}

fn resolve_path(source: &Path, raw: &str, trusted: bool) -> Result<Target, String> {
    // External URLs are never fetched or resolved as local paths.
    if raw.starts_with("//") {
        return Ok(Target::External);
    }
    let (url, fragment) = raw.split_once('#').unwrap_or((raw, ""));
    let path = url.split_once('?').map_or(url, |(path, _)| path);
    if let Some((scheme, _)) = path.split_once(':') {
        if scheme.eq_ignore_ascii_case("file") || scheme.len() == 1 {
            return Err("absolute file path is not allowed".into());
        }
        if !scheme.is_empty()
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        {
            return Ok(Target::External);
        }
    }
    let decoded = percent_decode_str(path)
        .decode_utf8()
        .map_err(|_| "invalid UTF-8 in local link")?;
    let anchor = percent_decode_str(fragment)
        .decode_utf8()
        .map_err(|_| "invalid UTF-8 in anchor")?
        .into_owned();
    if decoded.starts_with('/') || decoded.contains(['\\', ':', '\0']) {
        return Err("local link must use a relative path".into());
    }
    if decoded.is_empty() {
        return Ok(Target::Local {
            path: source.to_owned(),
            anchor,
        });
    }
    if trusted {
        let path = crate::scope::link_relative(Path::new(decoded.as_ref()))?;
        let mut target = source.parent().unwrap_or(Path::new("")).to_owned();
        for part in path.components() {
            if part != std::path::Component::ParentDir || target.ends_with("..") || !target.pop() {
                target.push(part);
            }
        }
        return Ok(Target::Local {
            path: target,
            anchor,
        });
    }
    let mut target = source.parent().unwrap_or(Path::new("")).to_owned();
    for part in decoded.split('/') {
        match part {
            "" | "." => (),
            ".." => {
                if !target.pop() {
                    return Err("link escapes project root".into());
                }
            }
            other => target.push(other),
        }
    }
    Ok(Target::Local {
        path: crate::scope::relative(&target)?,
        anchor,
    })
}

pub fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}
