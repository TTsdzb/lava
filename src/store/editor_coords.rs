//! NSH editor positions always refer to the UTF-16 index of the same snapshot.
use super::OpenTab;
use lava_core::text_coords::{Utf16LineIndex, Utf16Position};
use nsh_base::editor::{EditorApi, EditorPosition, EditorRange};
use std::ops::Range;
pub(crate) fn position(pos: Utf16Position) -> EditorPosition {
    EditorPosition::new(pos.line as u32, pos.column as u32)
}
pub(crate) fn range(text: &str, index: &Utf16LineIndex, bytes: Range<usize>) -> EditorRange {
    let r = index.utf8_range_to_utf16_range(text, bytes);
    EditorRange::new(position(r.start), position(r.end))
}
pub(crate) fn byte(tab: &OpenTab, pos: EditorPosition) -> usize {
    tab.line_index.utf16_pos_to_utf8_byte(
        &tab.buffer_source,
        Utf16Position {
            line: pos.line as usize,
            column: pos.column as usize,
        },
    )
}
pub(crate) fn primary(tab: &OpenTab, api: &EditorApi) -> Option<Range<usize>> {
    let s = api.selections().pop()?;
    let (a, b) = (byte(tab, s.anchor), byte(tab, s.head));
    Some(a.min(b)..a.max(b))
}
