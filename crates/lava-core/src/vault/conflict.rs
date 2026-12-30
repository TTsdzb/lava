//! Line ranges are zero-based and half-open. Preserve terminators (including CRLF)
//! in the diff so choosing either side round-trips even an unterminated last line.
use imara_diff::{Algorithm, Diff, InternedInput};
use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictHunk {
    pub index: usize,
    pub old_range: Range<usize>,
    pub new_range: Range<usize>,
    pub old_lines: Vec<String>,
    pub new_lines: Vec<String>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HunkChoice {
    KeepLocal,
    AcceptRemote,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineOrigin {
    Context,
    Local,
    Remote,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergedLine {
    pub line: usize,
    pub origin: LineOrigin,
    pub text: String,
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MergedResult {
    pub text: String,
    pub line_origins: Vec<MergedLine>,
}

pub fn compute_conflict_hunks(local: &str, remote: &str) -> Vec<ConflictHunk> {
    let input = InternedInput::new(local, remote);
    let diff = Diff::compute(Algorithm::Myers, &input);
    let lines = |tokens: &[imara_diff::Token]| {
        tokens
            .iter()
            .map(|&t| input.interner[t].to_owned())
            .collect()
    };
    diff.hunks()
        .enumerate()
        .map(|(index, h)| {
            let old_range = h.before.start as usize..h.before.end as usize;
            let new_range = h.after.start as usize..h.after.end as usize;
            ConflictHunk {
                index,
                old_lines: lines(&input.before[old_range.clone()]),
                new_lines: lines(&input.after[new_range.clone()]),
                old_range,
                new_range,
            }
        })
        .collect()
}
pub fn build_merged_preview(
    local: &str,
    remote: &str,
    hunks: &[ConflictHunk],
    choices: &[HunkChoice],
) -> MergedResult {
    let mut merged = MergedResult::default();
    let before: Vec<_> = local.split_inclusive('\n').collect();
    let after: Vec<_> = remote.split_inclusive('\n').collect();
    let mut append = |lines: &[&str], origin| {
        for &line in lines {
            merged.text.push_str(line);
            merged.line_origins.push(MergedLine {
                line: merged.line_origins.len() + 1,
                origin,
                text: line.trim_end_matches(['\r', '\n']).into(),
            });
        }
    };
    let mut cursor = 0;
    for h in hunks {
        let (Some(context), Some(old), Some(new)) = (
            before.get(cursor..h.old_range.start),
            before.get(h.old_range.clone()),
            after.get(h.new_range.clone()),
        ) else {
            continue;
        };
        append(context, LineOrigin::Context);
        if choices.get(h.index) == Some(&HunkChoice::AcceptRemote) {
            append(new, LineOrigin::Remote)
        } else {
            append(old, LineOrigin::Local)
        }
        cursor = h.old_range.end;
    }
    append(&before[cursor..], LineOrigin::Context);
    merged
}
