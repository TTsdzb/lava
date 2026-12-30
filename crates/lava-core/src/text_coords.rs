//! Zero-based coordinates for a single immutable text snapshot. Rebuild on edits.
//! Interior bytes and split surrogates round down. CR counts as a code unit,
//! so the offset between CR and LF also has a distinct, reversible position.
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Utf16Position {
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Utf16Range {
    pub start: Utf16Position,
    pub end: Utf16Position,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Utf16LineIndex {
    line_starts_utf8: Vec<usize>,
    line_starts_utf16: Vec<usize>,
}

impl Utf16LineIndex {
    pub fn new(text: &str) -> Self {
        let mut index = Self {
            line_starts_utf8: vec![0],
            line_starts_utf16: vec![0],
        };
        let mut units = 0;
        for (byte, ch) in text.char_indices() {
            units += ch.len_utf16();
            if ch == '\n' {
                index.line_starts_utf8.push(byte + 1);
                index.line_starts_utf16.push(units);
            }
        }
        index
    }

    pub fn line_start_utf8(&self, line: usize) -> Option<usize> {
        self.line_starts_utf8.get(line).copied()
    }

    pub fn line_of_byte(&self, byte: usize) -> usize {
        self.line_starts_utf8
            .partition_point(|&start| start <= byte)
            - 1
    }

    pub fn utf16_offset_to_utf8_byte(&self, text: &str, utf16_offset: usize) -> usize {
        let line = self
            .line_starts_utf16
            .partition_point(|&start| start <= utf16_offset)
            - 1;
        self.utf16_pos_to_utf8_byte(
            text,
            Utf16Position {
                line,
                column: utf16_offset - self.line_starts_utf16[line],
            },
        )
    }

    pub fn utf16_pos_to_utf8_byte(&self, text: &str, pos: Utf16Position) -> usize {
        let Some(&start) = self.line_starts_utf8.get(pos.line) else {
            return text.len();
        };
        let Some(rest) = text.get(start..) else {
            return text.len();
        };
        let mut remaining = pos.column;
        for (i, ch) in rest.char_indices() {
            if ch == '\n' || remaining < ch.len_utf16() {
                return start + i;
            }
            remaining -= ch.len_utf16();
        }
        text.len()
    }

    pub fn utf8_byte_to_utf16_pos(&self, text: &str, byte_offset: usize) -> Utf16Position {
        let end = text.floor_char_boundary(byte_offset);
        let line = self.line_of_byte(end);
        let start = text.floor_char_boundary(self.line_starts_utf8[line]);
        Utf16Position {
            line,
            column: text[start..end].encode_utf16().count(),
        }
    }

    pub fn utf8_byte_to_utf16_offset(&self, text: &str, byte_offset: usize) -> usize {
        let pos = self.utf8_byte_to_utf16_pos(text, byte_offset);
        self.line_starts_utf16[pos.line] + pos.column
    }

    pub fn utf8_range_to_utf16_range(&self, text: &str, range: Range<usize>) -> Utf16Range {
        Utf16Range {
            start: self.utf8_byte_to_utf16_pos(text, range.start),
            end: self.utf8_byte_to_utf16_pos(text, range.end),
        }
    }

    pub fn utf8_range_to_utf16_offsets(&self, text: &str, range: Range<usize>) -> Range<usize> {
        self.utf8_byte_to_utf16_offset(text, range.start)
            ..self.utf8_byte_to_utf16_offset(text, range.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_boundary_round_trips() {
        for s in ["", "abc", "中文", "😀", "👨‍👩‍👧‍👦", "a中😀B\r\n\n文\n"]
        {
            let index = Utf16LineIndex::new(s);
            for byte in 0..=s.len() {
                let floor = s.floor_char_boundary(byte);
                let units = s[..floor].encode_utf16().count();
                assert_eq!(index.utf8_byte_to_utf16_offset(s, byte), units);
                assert_eq!(index.utf16_offset_to_utf8_byte(s, units), floor);
                let pos = index.utf8_byte_to_utf16_pos(s, byte);
                assert_eq!(index.utf16_pos_to_utf8_byte(s, pos), floor);
            }
        }
    }

    #[test]
    fn crlf_ranges_and_trailing_line() {
        let s = "你\r\n😀A\n";
        let index = Utf16LineIndex::new(s);
        assert_eq!(index.line_starts_utf8, [0, 5, 11]);
        assert_eq!(index.line_starts_utf16, [0, 3, 7]);
        assert_eq!(index.utf8_range_to_utf16_offsets(s, 3..9), 1..5);
        assert_eq!(
            index.utf8_range_to_utf16_range(s, 3..9),
            Utf16Range {
                start: Utf16Position { line: 0, column: 1 },
                end: Utf16Position { line: 1, column: 2 },
            }
        );
        assert_eq!(
            index.utf8_byte_to_utf16_pos(s, s.len()),
            Utf16Position { line: 2, column: 0 }
        );
    }

    #[test]
    fn clamps_invalid_coordinates() {
        let s = "x😀\n文";
        let index = Utf16LineIndex::new(s);
        assert_eq!(index.utf16_offset_to_utf8_byte(s, 2), 1);
        assert_eq!(index.utf16_offset_to_utf8_byte(s, usize::MAX), s.len());
        assert_eq!(index.utf8_byte_to_utf16_offset(s, usize::MAX), 5);
        assert_eq!(
            index.utf16_pos_to_utf8_byte(
                s,
                Utf16Position {
                    line: 0,
                    column: usize::MAX
                }
            ),
            5
        );
        assert_eq!(
            index.utf16_pos_to_utf8_byte(
                s,
                Utf16Position {
                    line: usize::MAX,
                    column: 1
                }
            ),
            s.len()
        );
    }
}
