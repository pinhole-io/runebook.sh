use super::note_tree::remove_note_tree;
use super::*;

impl Vault {
    /// Create a folder. Parent folders are created.
    ///
    /// # Errors
    ///
    /// Returns [`Error::RootFolder`] for the root, or [`Error::FolderExists`].
    pub fn create_folder(&self, id: &FolderId) -> Result<()> {
        if id.is_root() {
            return Err(Error::RootFolder);
        }
        let path = self.folder_path(id)?;
        if fs::symlink_metadata(&path).is_ok() {
            return Err(Error::FolderExists { id: id.clone() });
        }
        fs::create_dir_all(&path).map_err(|source| Error::Io { path, source })
    }

    /// Rename a folder and the notes inside it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::RootFolder`], [`Error::FolderNotFound`], or [`Error::FolderExists`].
    pub fn rename_folder(&self, from: &FolderId, to: &FolderId) -> Result<()> {
        if from.is_root() || to.is_root() {
            return Err(Error::RootFolder);
        }
        let src = self.folder_path(from)?;
        require_folder(&src, from)?;
        if from == to {
            return Ok(());
        }
        let dest = self.folder_path(to)?;
        if fs::symlink_metadata(&dest).is_ok() {
            return Err(Error::FolderExists { id: to.clone() });
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|source| Error::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        fs::rename(&src, &dest).map_err(|source| Error::Io { path: dest, source })
    }

    /// Path of a screen recording beside `id`.
    ///
    /// The file name is `{stem}-{stamp}.mp4`. `stamp` is one safe path segment.
    /// The returned path stays inside the vault root.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidNoteId`] when `stamp` is empty, hidden, or has a
    /// slash. Returns [`Error::PathEscape`] when the path leaves the vault.
    pub fn recording_path(&self, id: &NoteId, stamp: &str) -> Result<PathBuf> {
        if stamp.contains('/') {
            return Err(Error::InvalidNoteId {
                raw: stamp.to_string(),
            });
        }
        validate_relative(stamp)?;
        let mut rel = id.parent().relative_path();
        rel.push(format!("{}-{stamp}.mp4", id.name()));
        let path = vault_join(&self.root, &rel)?;
        if !path.starts_with(&self.root) {
            return Err(Error::PathEscape { path });
        }
        Ok(path)
    }

    /// Resolve a media link in `note` to a file inside the vault.
    ///
    /// `href` is a relative path or a `file:` URL. The file must use a known
    /// video, audio, or image extension. The path cannot leave the vault, and
    /// a symlink is refused.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotMedia`], [`Error::MediaNotFound`], [`Error::PathEscape`],
    /// [`Error::Symlink`], or [`Error::Io`].
    pub fn media_file(&self, note: &NoteId, href: &str) -> Result<PathBuf> {
        media::resolve(&self.root, note, href)
    }

    /// Delete a folder of notes and media files.
    ///
    /// A known video, audio, or image file is removed with the folder. Any
    /// other non-note file stops the delete.
    ///
    /// # Errors
    ///
    /// Returns [`Error::RootFolder`], [`Error::FolderNotFound`], or [`Error::ForeignFile`].
    pub fn delete_folder(&self, id: &FolderId) -> Result<()> {
        if id.is_root() {
            return Err(Error::RootFolder);
        }
        let path = self.folder_path(id)?;
        require_folder(&path, id)?;
        ensure_note_tree(&path)?;
        remove_note_tree(&path)
    }

    pub(super) fn folder_path(&self, id: &FolderId) -> Result<PathBuf> {
        vault_join(&self.root, &id.relative_path())
    }
}
