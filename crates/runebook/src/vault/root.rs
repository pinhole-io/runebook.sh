use super::*;

impl Vault {
    /// Create a vault at `path` and write `runebook.toml`.
    ///
    /// `path` may be missing. An existing `runebook.toml` is an error.
    ///
    /// # Errors
    ///
    /// Returns [`Error::AlreadyExists`], [`Error::NotADirectory`],
    /// [`Error::InvalidVaultName`], or [`Error::Io`].
    pub fn create(path: impl AsRef<Path>, name: impl AsRef<str>) -> Result<Self> {
        let path = path.as_ref();
        let name = name.as_ref().trim();
        if name.is_empty() || name.chars().any(char::is_control) {
            return Err(Error::InvalidVaultName);
        }
        if path.exists() && !path.is_dir() {
            return Err(Error::NotADirectory {
                path: path.to_path_buf(),
            });
        }
        let marker = path.join(VAULT_FILE);
        if marker.exists() {
            return Err(Error::AlreadyExists {
                path: path.to_path_buf(),
            });
        }
        fs::create_dir_all(path).map_err(|source| Error::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let file = VaultFile {
            schema_version: SCHEMA_VERSION,
            name: name.to_string(),
        };
        let text = toml::to_string(&file).map_err(|source| Error::ConfigWrite {
            path: marker.clone(),
            source,
        })?;
        atomic_write(&marker, &text)?;
        Ok(Self {
            root: path.to_path_buf(),
            name: name.to_string(),
        })
    }

    /// Open a vault that already has `runebook.toml`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotAVault`], [`Error::NotADirectory`],
    /// [`Error::UnsupportedSchema`], [`Error::InvalidVaultName`],
    /// [`Error::Config`], or [`Error::Io`].
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if !path.exists() {
            return Err(Error::NotAVault {
                path: path.to_path_buf(),
            });
        }
        if !path.is_dir() {
            return Err(Error::NotADirectory {
                path: path.to_path_buf(),
            });
        }
        let marker = path.join(VAULT_FILE);
        if !marker.is_file() {
            return Err(Error::NotAVault {
                path: path.to_path_buf(),
            });
        }
        let text = fs::read_to_string(&marker).map_err(|source| Error::Io {
            path: marker.clone(),
            source,
        })?;
        let file: VaultFile = toml::from_str(&text).map_err(|source| Error::Config {
            path: marker,
            source,
        })?;
        if file.schema_version != SCHEMA_VERSION {
            return Err(Error::UnsupportedSchema {
                found: file.schema_version,
                expected: SCHEMA_VERSION,
            });
        }
        let name = file.name.trim();
        if name.is_empty() || name.chars().any(char::is_control) {
            return Err(Error::InvalidVaultName);
        }
        Ok(Self {
            root: path.to_path_buf(),
            name: name.to_string(),
        })
    }

    /// Absolute vault root.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Name from `runebook.toml`.
    pub fn name(&self) -> &str {
        &self.name
    }
}
