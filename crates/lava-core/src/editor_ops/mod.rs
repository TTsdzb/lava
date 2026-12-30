//! All offsets are UTF-8 bytes. Selections in edit results refer to the new text.
use crate::links::{LinkTarget, VaultPath, extract_links, parser};
use pulldown_cmark::{Event, Tag, TagEnd};
use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub range: Range<usize>,
    pub replacement: String,
}

fn http_url(s: &str) -> bool {
    let Some((scheme, rest)) = s.split_once("://") else {
        return false;
    };
    if !["http", "https"]
        .iter()
        .any(|v| scheme.eq_ignore_ascii_case(v))
        || rest.contains(|c: char| c.is_whitespace() || c.is_control())
        || rest.contains(['<', '>', '"', '\\'])
    {
        return false;
    }
    let authority = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .rsplit('@')
        .next()
        .unwrap_or_default();
    let (host, port) = if let Some(ip) = authority.strip_prefix('[') {
        let Some((ip, suffix)) = ip.split_once(']') else {
            return false;
        };
        if ip.parse::<std::net::Ipv6Addr>().is_err() {
            return false;
        }
        (ip, suffix)
    } else {
        let i = authority.find(':').unwrap_or(authority.len());
        let (name, suffix) = authority.split_at(i);
        if !name.trim_end_matches('.').split('.').all(|p| {
            !p.is_empty()
                && p.chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
        }) {
            return false;
        }
        (name, suffix)
    };
    !host.is_empty()
        && (port.is_empty()
            || port
                .strip_prefix(':')
                .is_some_and(|s| s.parse::<u16>().is_ok()))
}

pub fn url_paste_edit(text: &str, range: Range<usize>, paste: &str) -> Option<TextEdit> {
    let selected = text.get(range.clone())?;
    let url = paste.trim();
    if selected.is_empty()
        || selected.contains(['\r', '\n'])
        || http_url(selected.trim())
        || !http_url(url)
    {
        return None;
    }
    Some(TextEdit {
        range,
        replacement: format!("[{selected}]({url})"),
    })
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinitionLink {
    pub underline_utf8_range: Range<usize>,
    pub target: LinkTarget,
}
pub fn definition_link_at(
    note: &VaultPath,
    text: &str,
    cursor_byte: usize,
) -> Option<DefinitionLink> {
    if let Some(link) = extract_links(note, text)
        .into_iter()
        .filter(|l| l.source_range.contains(&cursor_byte))
        .min_by_key(|l| l.source_range.len())
    {
        return Some(DefinitionLink {
            underline_utf8_range: link.source_range,
            target: link.target,
        });
    }
    // The rewrite index deliberately records a reference destination once.
    // Navigation also accepts the labels at each use of the definition.
    if !text.contains("]:") {
        return None;
    }
    parser(text).into_offset_iter().find_map(|(event, span)| {
        if !span.contains(&cursor_byte) {
            return None;
        }
        match event {
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => {
                Some(DefinitionLink {
                    underline_utf8_range: span,
                    target: LinkTarget::resolve(note, &dest_url)?,
                })
            }
            _ => None,
        }
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableAction {
    pub edit: Option<TextEdit>,
    pub selection: Range<usize>,
}
struct Cell {
    start: usize,
    content: Range<usize>,
}
struct Row {
    span: Range<usize>,
    cells: Vec<Cell>,
}
struct Table {
    rows: Vec<Row>,
    row: usize,
    col: usize,
    columns: usize,
    separator_end: usize,
}

impl Table {
    fn at(text: &str, cursor: usize) -> Option<Self> {
        if !text.is_char_boundary(cursor) {
            return None;
        }
        let mut events = parser(text).into_offset_iter();
        let (columns, table) = events.find_map(|(event, span)| match event {
            Event::Start(Tag::Table(cols)) if span.start <= cursor && cursor <= span.end => {
                Some((cols.len(), span))
            }
            _ => None,
        })?;
        let mut rows = Vec::new();
        for (e, span) in events {
            match e {
                Event::Start(Tag::TableHead | Tag::TableRow) => {
                    let end = span.start + text[span.clone()].trim_end_matches(['\n', '\r']).len();
                    rows.push(Row {
                        span: span.start..end,
                        cells: vec![],
                    });
                }
                Event::Start(Tag::TableCell) => {
                    let row = rows.last_mut()?;
                    if span.start > row.span.end {
                        continue;
                    }
                    let raw = &text[span.start..span.end.min(row.span.end)];
                    let start = span.start
                        + if raw.trim().is_empty() {
                            raw.len() / 2
                        } else {
                            raw.len() - raw.trim_start().len()
                        };
                    let start = text.floor_char_boundary(start);
                    row.cells.push(Cell {
                        start: span.start,
                        content: start..start + raw.trim().len(),
                    });
                }
                Event::End(TagEnd::Table) => break,
                _ => {}
            }
        }
        let row = rows
            .iter()
            .position(|r| r.span.start <= cursor && cursor <= r.span.end)?;
        let cells = &rows[row].cells;
        let col = cells.iter().rposition(|r| r.start <= cursor).unwrap_or(0);
        let separator_start = rows[0].span.end + text[rows[0].span.end..table.end].find('\n')? + 1;
        let separator_end = separator_start
            + text[separator_start..table.end]
                .split(['\r', '\n'])
                .next()?
                .len();
        Some(Self {
            rows,
            row,
            col,
            columns,
            separator_end,
        })
    }
    fn insert(&self, text: &str) -> TableAction {
        // Never insert between the header and the alignment row.
        let after = if self.row == 0 {
            self.separator_end
        } else {
            self.rows[self.row].span.end
        };
        let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let suffix = if text[after..].starts_with(['\r', '\n']) {
            ""
        } else {
            nl
        };
        let replacement = format!("{nl}|{}{suffix}", "  |".repeat(self.columns));
        let at = after + nl.len() + 2;
        TableAction {
            edit: Some(TextEdit {
                range: after..after,
                replacement,
            }),
            selection: at..at,
        }
    }
}

pub fn table_tab_edit(text: &str, cursor: usize, backwards: bool) -> Option<TableAction> {
    let table = Table::at(text, cursor)?;
    let i = table.rows[..table.row]
        .iter()
        .map(|r| r.cells.len())
        .sum::<usize>()
        + table.col;
    let next = if backwards { i.checked_sub(1)? } else { i + 1 };
    Some(match table.rows.iter().flat_map(|r| &r.cells).nth(next) {
        Some(cell) => TableAction {
            edit: None,
            selection: cell.content.clone(),
        },
        None => {
            let action = table.insert(text);
            let insertion = action.edit.as_ref()?;
            let mut updated = text.to_owned();
            updated.replace_range(insertion.range.clone(), &insertion.replacement);
            let at = action.selection.start;
            let Ok(Some(edit)) = crate::format::format_table_at(&updated, at, &Default::default())
            else {
                return Some(action);
            };
            // The suffix starts at the original boundary after the inserted row.
            let suffix_len = updated.len() - insertion.range.start - insertion.replacement.len();
            updated.replace_range(edit.range, &edit.replacement);
            let end = updated.len() - suffix_len;
            let prefix = updated[..end].trim_end_matches(['\r', '\n']);
            let line = prefix.rsplit('\n').next()?;
            let caret = prefix.len() - line.len() + line.find('|')? + 2;
            TableAction {
                edit: Some(changed_range(text, &updated)),
                selection: caret..caret,
            }
        }
    })
}

pub fn table_enter_edit(text: &str, cursor: usize) -> Option<TableAction> {
    let table = Table::at(text, cursor)?;
    let row = &table.rows[table.row];
    if table.row > 0
        && table.row + 1 == table.rows.len()
        && text[row.span.clone()]
            .chars()
            .all(|c| c == '|' || c.is_whitespace())
    {
        let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let at = row.span.start + nl.len();
        return Some(TableAction {
            edit: Some(TextEdit {
                range: row.span.clone(),
                replacement: nl.into(),
            }),
            selection: at..at,
        });
    }
    Some(table.insert(text))
}

/// Zero-based source line -> estimated vertical fraction. Blank source lines
/// collapse in the preview, and a heading occupies more height than a prose line.
pub fn build_scroll_anchors(text: &str) -> Vec<(usize, f32)> {
    let breaks: Vec<_> = text.match_indices('\n').map(|(i, _)| i).collect();
    let line = |i| breaks.partition_point(|&b| b < i);
    let mut out = vec![(0, 0.)];
    let mut weight = 0f32;
    let mut depth = 0;
    for (e, span) in parser(text).into_offset_iter() {
        let start = line(span.start);
        match e {
            Event::End(_) => {
                depth -= 1;
                continue;
            }
            Event::Start(_) => {
                depth += 1;
                if depth > 1 {
                    continue;
                }
            }
            _ if depth > 0 => continue,
            _ => {}
        }
        if out.last().is_some_and(|&(line, _)| start > line) {
            weight += 0.5;
            out.push((start, weight))
        }
        weight += match e {
            Event::Start(Tag::Heading { .. }) => 2.,
            Event::Start(Tag::CodeBlock(_)) => (line(span.end) - start).max(1) as f32,
            _ => text[span]
                .lines()
                .map(|s| s.chars().count().div_ceil(64).max(1) as f32)
                .sum::<f32>()
                .max(1.),
        };
    }
    let end = breaks.len().max(1);
    let total = match out.last() {
        Some(&(last, total)) if last >= end => total,
        _ => {
            let total = weight.max(1.);
            out.push((end, total));
            total
        }
    };
    for (_, f) in &mut out {
        *f /= total
    }
    out
}
fn interpolate(a: &[(usize, f32)], x: f32, reverse: bool) -> f32 {
    let pair = |(l, f): (usize, f32)| {
        if reverse {
            (f, l as f32)
        } else {
            (l as f32, f)
        }
    };
    let i = a.partition_point(|&p| pair(p).0 <= x);
    if i == 0 {
        return 0.;
    }
    let (x0, y0) = pair(a[i - 1]);
    let Some(&p) = a.get(i) else { return y0 };
    let (x1, y1) = pair(p);
    y0 + (x - x0) / (x1 - x0) * (y1 - y0)
}
pub fn source_line_to_fraction(a: &[(usize, f32)], line: f32) -> f32 {
    interpolate(a, line, false)
}
pub fn fraction_to_source_line(a: &[(usize, f32)], fraction: f32) -> f32 {
    interpolate(a, fraction, true)
}

/// Minimal contiguous replacement for changes originating outside the editor.
pub fn changed_range(old: &str, new: &str) -> TextEdit {
    let start = old.floor_char_boundary(
        old.bytes()
            .zip(new.bytes())
            .take_while(|(a, b)| a == b)
            .count(),
    );
    let suffix = old[start..]
        .chars()
        .rev()
        .zip(new[start..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(c, _)| c.len_utf8())
        .sum::<usize>();
    TextEdit {
        range: start..old.len() - suffix,
        replacement: new[start..new.len() - suffix].into(),
    }
}

pub fn wrap_selection(
    text: &str,
    range: Range<usize>,
    before: &str,
    after: &str,
) -> (TextEdit, Range<usize>) {
    let start = range.start + before.len();
    let selected = &text[range.clone()];
    let selection = start..start + selected.len();
    let replacement = format!("{before}{selected}{after}");
    (TextEdit { range, replacement }, selection)
}
