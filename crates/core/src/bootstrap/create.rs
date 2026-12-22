//! The creation of a workspace in a directory.

use std::path::{Path, PathBuf};

use super::BootstrapError;
use crate::agents_md::{self, Placement};
use crate::config_model;
use crate::extensions::context_file::CONTEXT_FILE;
use crate::files::{ReadFiles, WriteFiles};
use crate::termination::ConfigError;
use crate::workspace_files::LOCAL_CONFIG_FILE;

pub struct Created {
    pub root: PathBuf,
    pub agents_md: Placement,
}

#[derive(Debug, thiserror::Error)]
pub enum CreateError {
    #[error("{0}")]
    Bootstrap(#[from] BootstrapError),
    #[error("{0}")]
    Config(#[source] Box<ConfigError>),
}

pub fn create(
    writer: &dyn WriteFiles,
    files: &dyn ReadFiles,
    cwd: &Path,
    version: &str,
    program: &'static str,
) -> Result<Created, CreateError> {
    let path = cwd.join(".winter/config.toml");
    let conflict = || BootstrapError::AlreadyInitialized {
        path: path.clone(),
        program,
    };
    if files.exists(&path) || files.read_link(&path).ok().flatten().is_some() {
        return Err(conflict().into());
    }
    let write_error = |path: PathBuf, cause| {
        CreateError::Config(Box::new(ConfigError::FileWrite { path, cause }))
    };
    writer
        .create_dir_all(&cwd.join(".winter"))
        .map_err(|e| write_error(path.clone(), e))?;
    let content = format!(
        "[versions]\nworkspace = {}\n",
        toml::Value::String(version.to_owned())
    );
    let mut appeared = false;
    writer
        .update(&path, &mut |current| {
            if current.is_some() {
                appeared = true;
                None
            } else {
                Some(content.as_bytes().to_vec())
            }
        })
        .map_err(|e| write_error(path.clone(), e))?;
    if appeared {
        return Err(conflict().into());
    }
    let import = files.is_file(&cwd.join(CONTEXT_FILE)) && local_import(files, cwd);
    let agents_md =
        agents_md::place(writer, cwd, import).map_err(|e| write_error(cwd.join("AGENTS.md"), e))?;
    Ok(Created {
        root: cwd.to_owned(),
        agents_md,
    })
}

/// Whether a local configuration already at `cwd` lets the block import `AGENTS.winter.md`. The configuration
/// written here sets no such key, so only the local file can opt out; one that cannot be read as TOML says
/// nothing, and the import is placed.
fn local_import(files: &dyn ReadFiles, cwd: &Path) -> bool {
    files
        .read(&cwd.join(LOCAL_CONFIG_FILE))
        .ok()
        .flatten()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|text| text.parse::<toml::Table>().ok())
        .is_none_or(|table| config_model::import_agents_winter(&table))
}
