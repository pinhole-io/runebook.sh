use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::fsutil::atomic_write;
use crate::index::{NoteRecord, VaultIndex};
use crate::kind::{self, NoteKind};
use crate::links::{WikiTarget, parse_wiki_links};
use crate::media::{self, is_media_path};
use crate::note::{FolderId, NoteId, validate_relative, vault_join};
use crate::task::collect_tasks;

mod folder;
mod note_tree;
mod root;

const SCHEMA_VERSION: u32 = 1;
const VAULT_FILE: &str = "runebook.toml";
const SEARCH_HITS: usize = 20;
const EXCERPT_CAP: usize = 120;

/// One folder of markdown notes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vault {
    root: PathBuf,
    name: String,
}

/// Top-level file tree. The root folder itself is not an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultTree {
    /// Children of the vault root, folders first.
    pub children: Vec<TreeEntry>,
}

/// One note whose body contains a search query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    /// Note id.
    pub id: NoteId,
    /// First matching line, clipped to 120 characters.
    pub excerpt: String,
}

/// Notes that match a body search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteSearch {
    /// Matching notes. This holds at most 20 hits.
    pub hits: Vec<SearchHit>,
    /// `true` when more notes match than [`Self::hits`] holds.
    pub truncated: bool,
}

/// Fingerprint of the folders and notes [`Vault::tree`] shows.
///
/// Equal stamps mean those paths and the note bytes are unchanged.
/// Hidden paths, symlinks, and non-note files are ignored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultStamp {
    marks: Vec<StampMark>,
}

/// A folder or a note in [`VaultTree`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeEntry {
    /// A directory under the vault.
    Folder {
        /// Folder id relative to the vault root.
        id: FolderId,
        /// Last path segment.
        name: String,
        /// Nested folders and notes.
        children: Vec<TreeEntry>,
    },
    /// A markdown note.
    Note {
        /// Note id.
        id: NoteId,
        /// File stem.
        name: String,
        /// Kind read from the file header. A missing header is Book.
        kind: NoteKind,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum StampMark {
    Folder(String),
    Note {
        id: String,
        secs: u64,
        nanos: u32,
        len: u64,
    },
}

#[derive(Debug, Serialize, Deserialize)]
struct VaultFile {
    schema_version: u32,
    name: String,
}

fn require_note_file(path: &Path, id: &NoteId) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(Error::Symlink {
            path: path.to_path_buf(),
        }),
        Ok(meta) if meta.is_file() => Ok(()),
        Ok(_) => Err(Error::NoteNotFound { id: id.clone() }),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
            Err(Error::NoteNotFound { id: id.clone() })
        }
        Err(source) => Err(Error::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

fn require_folder(path: &Path, id: &FolderId) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(Error::Symlink {
            path: path.to_path_buf(),
        }),
        Ok(meta) if meta.is_dir() => Ok(()),
        Ok(_) => Err(Error::FolderNotFound { id: id.clone() }),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
            Err(Error::FolderNotFound { id: id.clone() })
        }
        Err(source) => Err(Error::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

fn read_note_kind(path: &Path) -> Result<NoteKind> {
    let mut file = fs::File::open(path).map_err(|source| Error::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut buf = [0u8; 256];
    let read = file.read(&mut buf).map_err(|source| Error::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(kind::kind_from_prefix(&buf[..read]))
}

fn excerpt(text: &str, needle: &str) -> String {
    for line in text.lines() {
        if line.to_lowercase().contains(needle) {
            return clip_chars(line, EXCERPT_CAP);
        }
    }
    clip_chars(text, EXCERPT_CAP)
}

fn clip_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let end = text
        .char_indices()
        .nth(max_chars)
        .map(|(index, _)| index)
        .unwrap_or(text.len());
    format!("{}…", &text[..end])
}

fn collect_ids(entries: &[TreeEntry], ids: &mut Vec<NoteId>) {
    for entry in entries {
        match entry {
            TreeEntry::Note { id, .. } => ids.push(id.clone()),
            TreeEntry::Folder { children, .. } => collect_ids(children, ids),
        }
    }
}

struct VisibleItem {
    name: String,
    path: PathBuf,
    is_dir: bool,
}

/// Files and folders the tree shows. Hidden names and symlinks are skipped.
fn list_visible(dir: &Path) -> Result<Vec<VisibleItem>> {
    let read = fs::read_dir(dir).map_err(|source| Error::Io {
        path: dir.to_path_buf(),
        source,
    })?;
    let mut items = Vec::new();
    for item in read {
        let item = item.map_err(|source| Error::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        let Some(name) = item.file_name().into_string().ok() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let file_type = item.file_type().map_err(|source| Error::Io {
            path: item.path(),
            source,
        })?;
        if file_type.is_symlink() || (!file_type.is_dir() && !file_type.is_file()) {
            continue;
        }
        items.push(VisibleItem {
            name,
            path: item.path(),
            is_dir: file_type.is_dir(),
        });
    }
    Ok(items)
}

fn read_children(root: &Path, folder: &FolderId) -> Result<Vec<TreeEntry>> {
    let dir = vault_join(root, &folder.relative_path())?;
    let mut entries = Vec::new();
    for item in list_visible(&dir)? {
        if item.is_dir {
            let id = folder.join_folder(&item.name)?;
            let children = read_children(root, &id)?;
            entries.push(TreeEntry::Folder {
                id,
                name: item.name,
                children,
            });
            continue;
        }
        let Some(stem) = item.name.strip_suffix(".md") else {
            continue;
        };
        let id = folder.join_note(stem)?;
        let kind = read_note_kind(&item.path)?;
        entries.push(TreeEntry::Note {
            id,
            name: stem.to_string(),
            kind,
        });
    }
    entries.sort_by(|left, right| {
        rank(left)
            .cmp(&rank(right))
            .then_with(|| sort_name(left).cmp(&sort_name(right)))
    });
    Ok(entries)
}

fn stamp_folder(root: &Path, folder: &FolderId, marks: &mut Vec<StampMark>) -> Result<()> {
    let dir = vault_join(root, &folder.relative_path())?;
    for item in list_visible(&dir)? {
        if item.is_dir {
            let id = folder.join_folder(&item.name)?;
            marks.push(StampMark::Folder(id.as_str().to_string()));
            stamp_folder(root, &id, marks)?;
            continue;
        }
        let Some(stem) = item.name.strip_suffix(".md") else {
            continue;
        };
        let id = folder.join_note(stem)?;
        let meta = fs::symlink_metadata(&item.path).map_err(|source| Error::Io {
            path: item.path.clone(),
            source,
        })?;
        let (secs, nanos) = modified_parts(&meta);
        marks.push(StampMark::Note {
            id: id.as_str().to_string(),
            secs,
            nanos,
            len: meta.len(),
        });
    }
    Ok(())
}

fn modified_parts(meta: &fs::Metadata) -> (u64, u32) {
    let Ok(modified) = meta.modified() else {
        return (0, 0);
    };
    match modified.duration_since(std::time::UNIX_EPOCH) {
        Ok(elapsed) => (elapsed.as_secs(), elapsed.subsec_nanos()),
        Err(_) => (0, 0),
    }
}

fn rank(entry: &TreeEntry) -> u8 {
    match entry {
        TreeEntry::Folder { .. } => 0,
        TreeEntry::Note { .. } => 1,
    }
}

fn sort_name(entry: &TreeEntry) -> String {
    match entry {
        TreeEntry::Folder { name, .. } | TreeEntry::Note { name, .. } => name.to_lowercase(),
    }
}

fn ensure_note_tree(dir: &Path) -> Result<()> {
    let read = fs::read_dir(dir).map_err(|source| Error::Io {
        path: dir.to_path_buf(),
        source,
    })?;
    for item in read {
        let item = item.map_err(|source| Error::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        let path = item.path();
        let file_type = item.file_type().map_err(|source| Error::Io {
            path: path.clone(),
            source,
        })?;
        if file_type.is_symlink() || (!file_type.is_dir() && !is_kept_file(&path)) {
            return Err(Error::ForeignFile { path });
        }
        if file_type.is_dir() {
            ensure_note_tree(&path)?;
        }
    }
    Ok(())
}

fn is_note_file(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "md")
}

fn is_kept_file(path: &Path) -> bool {
    is_note_file(path) || is_media_path(path)
}
