use percent_encoding::{AsciiSet, CONTROLS, percent_decode_str, utf8_percent_encode};
use std::path::{Path, PathBuf};
use thiserror::Error;

/// A decoded, lexically confined vault path. Filesystem callers must also
/// check symlink targets before following them outside a trusted directory.
#[derive(
    serde::Serialize, serde::Deserialize, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash,
)]
#[serde(try_from = "String")]
pub struct VaultPath(String);

#[derive(Debug, Error, Eq, PartialEq)]
pub enum VaultPathError {
    #[error("path escapes the vault")]
    EscapesVault,
    #[error("invalid vault path")]
    InvalidPath,
}

impl VaultPath {
    /// Accept a literal path. Only Markdown destinations are percent-decoded.
    pub fn from_vault_root(raw: &str) -> Result<Self, VaultPathError> {
        let mut parts = Vec::new();
        for part in raw.split(['/', '\\']) {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop().ok_or(VaultPathError::EscapesVault)?;
                }
                // Reject drive prefixes, NTFS alternate streams and NUL on all platforms.
                _ if part.contains([':', '\0']) => return Err(VaultPathError::InvalidPath),
                _ => parts.push(part),
            }
        }
        Ok(Self(format!("/{}", parts.join("/"))))
    }

    pub fn resolve_from(base_note: &Self, raw_link: &str) -> Result<Self, VaultPathError> {
        let destination = raw_link.split('#').next().unwrap_or_default();
        if destination.is_empty() {
            return Ok(base_note.clone());
        }
        let decoded = percent_decode_str(destination)
            .decode_utf8()
            .map_err(|_| VaultPathError::InvalidPath)?;
        if decoded.starts_with(['/', '\\']) {
            Self::from_vault_root(&decoded)
        } else {
            let (dir, _) = base_note
                .0
                .rsplit_once('/')
                .ok_or(VaultPathError::InvalidPath)?;
            Self::from_vault_root(&format!("{dir}/{decoded}"))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn to_fs_path(&self, vault_root: &Path) -> PathBuf {
        let mut out = vault_root.to_owned();
        for part in self.0[1..].split('/').filter(|p| !p.is_empty()) {
            out.push(part);
        }
        out
    }

    pub fn from_fs_path(vault_root: &Path, abs: &Path) -> Result<Self, VaultPathError> {
        let rel = abs
            .strip_prefix(vault_root)
            .map_err(|_| VaultPathError::EscapesVault)?;
        Self::from_vault_root(rel.to_str().ok_or(VaultPathError::InvalidPath)?)
    }

    pub fn parent(&self) -> Option<Self> {
        let (dir, name) = self.0.rsplit_once('/')?;
        if name.is_empty() {
            return None;
        }
        Some(Self(if dir.is_empty() {
            "/".into()
        } else {
            dir.into()
        }))
    }

    pub fn file_name(&self) -> Option<&str> {
        Path::new(&self.0).file_name()?.to_str()
    }
    pub fn extension(&self) -> Option<&str> {
        Path::new(&self.0).extension()?.to_str()
    }

    pub fn to_markdown_link(&self) -> String {
        const SPECIAL: &AsciiSet = &CONTROLS
            .add(b' ')
            .add(b'%')
            .add(b'#')
            .add(b'?')
            .add(b'(')
            .add(b')')
            .add(b'<')
            .add(b'>')
            .add(b'"');
        // Keep non-ASCII text readable in the Markdown source.
        let mut link = String::new();
        for ch in self.0.chars() {
            if ch.is_ascii() {
                link.extend(utf8_percent_encode(ch.encode_utf8(&mut [0; 4]), SPECIAL));
            } else {
                link.push(ch);
            }
        }
        link
    }

    pub fn root() -> Self {
        Self("/".into())
    }

    /// Replace whole components only, including the path itself.
    pub fn rebase(&self, old: &Self, new: &Self) -> Option<Self> {
        if self == old {
            return Some(new.clone());
        }
        let tail = self
            .0
            .strip_prefix(old.0.trim_end_matches('/'))?
            .strip_prefix('/')?;
        Self::from_vault_root(&format!("{}/{tail}", new.0)).ok()
    }

    pub fn is_note(&self) -> bool {
        self.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
    }
}

impl TryFrom<String> for VaultPath {
    type Error = VaultPathError;
    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::from_vault_root(&raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_components_and_separators() -> Result<(), VaultPathError> {
        let path = VaultPath::from_vault_root(r"notes\.\sub/..//note.md")?;
        assert_eq!(path.as_str(), "/notes/note.md");
        assert_eq!(path.file_name(), Some("note.md"));
        assert_eq!(path.extension(), Some("md"));
        let Some(root) = path.parent().and_then(|dir| dir.parent()) else {
            panic!("missing vault root for {path:?}");
        };
        assert_eq!(root.as_str(), "/");
        assert_eq!(root.parent(), None);
        assert_eq!(root.file_name(), None);
        Ok(())
    }

    #[test]
    fn resolves_relative_absolute_and_fragment_links() -> Result<(), VaultPathError> {
        let base = VaultPath::from_vault_root("/notes/a/b.md")?;
        for (raw, expected) in [
            ("./c", "/notes/a/c"),
            ("c", "/notes/a/c"),
            (r"..\文%20档.md#标题", "/notes/文 档.md"),
            ("/a", "/a"),
            ("#标题", base.as_str()),
        ] {
            assert_eq!(VaultPath::resolve_from(&base, raw)?.as_str(), expected);
        }
        Ok(())
    }

    #[test]
    fn markdown_and_disk_round_trip_without_double_decoding() -> Result<(), VaultPathError> {
        let root = Path::new("/vault");
        let path = VaultPath::from_fs_path(root, Path::new("/vault/中文 #%20.md"))?;
        assert_eq!(path.to_markdown_link(), "/中文%20%23%2520.md");
        assert_eq!(
            VaultPath::resolve_from(&path, &path.to_markdown_link())?,
            path
        );
        assert_eq!(path.to_fs_path(root), root.join("中文 #%20.md"));
        Ok(())
    }

    #[test]
    fn rejects_escape_after_decoding() -> Result<(), VaultPathError> {
        let base = VaultPath::from_vault_root("note.md")?;
        for raw in [
            "../../etc/passwd",
            "..%5c..",
            "/%2e%2e%2fsecret",
            r"..\outside",
        ] {
            assert_eq!(
                VaultPath::resolve_from(&base, raw),
                Err(VaultPathError::EscapesVault)
            );
        }
        for raw in ["C:/secret", "/%FF", "a%00"] {
            assert!(VaultPath::resolve_from(&base, raw).is_err());
        }
        assert!(VaultPath::from_fs_path(Path::new("/vault"), Path::new("/vault2/a")).is_err());
        Ok(())
    }
}
