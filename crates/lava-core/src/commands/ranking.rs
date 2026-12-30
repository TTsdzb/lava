use super::{CommandDescriptor, CommandRegistry};
use crate::{completion::CompletionSnapshot, links::VaultPath};
use nucleo_matcher::{
    Matcher, Utf32Str,
    pattern::{CaseMatching, Normalization, Pattern},
};
use std::cmp::Reverse;

fn scorer(query: &str) -> impl FnMut(&str) -> Option<u32> {
    let pattern = Pattern::parse(query, CaseMatching::Ignore, Normalization::Smart);
    let mut matcher = Matcher::new(nucleo_matcher::Config::DEFAULT);
    let mut buf = Vec::new();
    move |text| pattern.score(Utf32Str::new(text, &mut buf), &mut matcher)
}

pub fn rank_commands(query: &str, wide: bool) -> Vec<&'static CommandDescriptor> {
    let mut score = scorer(query);
    let mut entries = CommandRegistry
        .all()
        .iter()
        .filter(|c| wide || !c.desktop_only)
        .filter_map(|c| {
            let best = std::iter::once(c.label)
                .chain(c.keywords.iter().copied())
                .filter_map(&mut score)
                .max()?;
            Some((Reverse(best), c))
        })
        .collect::<Vec<_>>();
    entries.sort_by_key(|e| e.0);
    entries.into_iter().map(|(_, c)| c).collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteMatch {
    pub path: VaultPath,
    pub title: String,
    pub anchor: Option<String>,
}
pub fn rank_notes(
    snapshot: &CompletionSnapshot,
    current: Option<&VaultPath>,
    query: &str,
) -> Vec<NoteMatch> {
    let (note, heading) = query
        .split_once('#')
        .map_or((query, None), |(n, h)| (n.trim(), Some(h.trim())));
    let mut score = scorer(note);
    let mut heading_score = heading.map(scorer);
    let mut entries = Vec::new();
    for path in &snapshot.note_paths {
        let file = path.file_name().unwrap_or_default();
        let title = file.rsplit_once('.').map_or(file, |(t, _)| t);
        let headings = snapshot
            .headings_by_note
            .get(path)
            .map_or(&[][..], Vec::as_slice);
        let h1 = headings
            .iter()
            .find(|h| h.level == 1)
            .map(|h| h.text.as_str());
        let Some(rank) = score(title)
            .max(score(path.as_str()))
            .max(h1.and_then(&mut score))
        else {
            continue;
        };
        if let Some(ref mut subscore) = heading_score {
            if note.is_empty() && Some(path) != current {
                continue;
            }
            for h in headings {
                if let Some(sub) = subscore(&h.text) {
                    entries.push((
                        Reverse(rank + sub),
                        NoteMatch {
                            path: path.clone(),
                            title: format!("{title} › {}", h.text),
                            anchor: Some(h.anchor.clone()),
                        },
                    ));
                }
            }
        } else {
            entries.push((
                Reverse(rank),
                NoteMatch {
                    path: path.clone(),
                    title: title.to_owned(),
                    anchor: None,
                },
            ));
        }
    }
    entries.sort_by_key(|e| e.0);
    entries.into_iter().map(|(_, m)| m).collect()
}
