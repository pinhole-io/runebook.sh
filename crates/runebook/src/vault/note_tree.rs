use super::*;

impl Vault {
    /// Scan notes and their wiki links.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Io`] or [`Error::NotUtf8`] when a note cannot be read.
    pub fn notes(&self) -> Result<VaultIndex> {
        let tree = self.tree()?;
        let mut ids = Vec::new();
        collect_ids(&tree.children, &mut ids);
        let mut notes = BTreeMap::new();
        for id in ids {
            let text = self.read(&id)?;
            let (_, body) = kind::decode_note(&text);
            let links = parse_wiki_links(body)
                .into_iter()
                .map(|link| link.target)
                .collect::<Vec<WikiTarget>>();
            let tasks = collect_tasks(body);
            notes.insert(id, NoteRecord { links, tasks });
        }
        Ok(VaultIndex::from_notes(notes))
    }

    /// Find notes whose body contains `query`.
    ///
    /// The match ignores case. The kind header is not part of the body.
    /// An empty query returns no hits. At most 20 hits are returned.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Io`] or [`Error::NotUtf8`] when a note cannot be read.
    pub fn search(&self, query: &str) -> Result<NoteSearch> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(NoteSearch {
                hits: Vec::new(),
                truncated: false,
            });
        }
        let needle = query.to_lowercase();
        let tree = self.tree()?;
        let mut ids = Vec::new();
        collect_ids(&tree.children, &mut ids);
        let mut hits = Vec::new();
        let mut truncated = false;
        for id in ids {
            let text = self.read(&id)?;
            let (_, body) = kind::decode_note(&text);
            if !body.to_lowercase().contains(&needle) {
                continue;
            }
            if hits.len() == SEARCH_HITS {
                truncated = true;
                break;
            }
            hits.push(SearchHit {
                id,
                excerpt: excerpt(body, &needle),
            });
        }
        Ok(NoteSearch { hits, truncated })
    }

    /// List folders and notes. Hidden paths and symlinks are skipped.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Io`] when a directory cannot be read.
    /// Returns [`Error::InvalidNoteId`] when a file name is not a safe id.
    pub fn tree(&self) -> Result<VaultTree> {
        Ok(VaultTree {
            children: read_children(&self.root, &FolderId::root())?,
        })
    }

    /// Fingerprint the folders and notes [`Self::tree`] shows.
    ///
    /// A byte change in a note changes the stamp.
    /// Hidden paths, symlinks, and other files do not.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Io`] when a directory cannot be read.
    /// Returns [`Error::InvalidNoteId`] when a file name is not a safe id.
    pub fn stamp(&self) -> Result<VaultStamp> {
        let mut marks = Vec::new();
        stamp_folder(&self.root, &FolderId::root(), &mut marks)?;
        marks.sort();
        Ok(VaultStamp { marks })
    }

    /// Read a note as UTF-8.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoteNotFound`], [`Error::NotUtf8`], [`Error::Symlink`],
    /// or [`Error::Io`].
    pub fn read(&self, id: &NoteId) -> Result<String> {
        let path = self.note_path(id)?;
        require_note_file(&path, id)?;
        let bytes = fs::read(&path).map_err(|source| Error::Io {
            path: path.clone(),
            source,
        })?;
        String::from_utf8(bytes).map_err(|_| Error::NotUtf8 { id: id.clone() })
    }

    /// Replace the body of an existing note.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoteNotFound`] when the note is missing.
    /// Returns [`Error::Symlink`] when the path is a symlink.
    pub fn write(&self, id: &NoteId, contents: &str) -> Result<()> {
        let path = self.note_path(id)?;
        require_note_file(&path, id)?;
        atomic_write(&path, contents)
    }

    /// Create a note and any missing parent folders.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoteExists`] when the file is already present.
    pub fn create_note(&self, id: &NoteId, contents: &str) -> Result<()> {
        let path = self.note_path(id)?;
        if fs::symlink_metadata(&path).is_ok() {
            return Err(Error::NoteExists { id: id.clone() });
        }
        atomic_write(&path, contents)
    }

    /// Rename a note. Parent folders for `to` are created.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoteNotFound`] or [`Error::NoteExists`].
    /// Returns [`Error::Symlink`] when the source is a symlink.
    pub fn rename_note(&self, from: &NoteId, to: &NoteId) -> Result<()> {
        let src = self.note_path(from)?;
        require_note_file(&src, from)?;
        if from == to {
            return Ok(());
        }
        let dest = self.note_path(to)?;
        if fs::symlink_metadata(&dest).is_ok() {
            return Err(Error::NoteExists { id: to.clone() });
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|source| Error::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        fs::rename(&src, &dest).map_err(|source| Error::Io { path: dest, source })
    }

    /// Delete one note file.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoteNotFound`] when the file is missing.
    /// Returns [`Error::Symlink`] when the path is a symlink.
    pub fn delete_note(&self, id: &NoteId) -> Result<()> {
        let path = self.note_path(id)?;
        require_note_file(&path, id)?;
        fs::remove_file(&path).map_err(|source| Error::Io { path, source })
    }

    pub(super) fn note_path(&self, id: &NoteId) -> Result<PathBuf> {
        vault_join(&self.root, &id.relative_path())
    }
}

pub(super) fn remove_note_tree(dir: &Path) -> Result<()> {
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
        if file_type.is_dir() {
            remove_note_tree(&path)?;
        } else {
            fs::remove_file(&path).map_err(|source| Error::Io {
                path: path.clone(),
                source,
            })?;
        }
    }
    fs::remove_dir(dir).map_err(|source| Error::Io {
        path: dir.to_path_buf(),
        source,
    })
}
