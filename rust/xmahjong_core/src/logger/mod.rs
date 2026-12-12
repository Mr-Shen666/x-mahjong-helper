pub mod flow;

pub use flow::FlowLogger;

use anyhow::Result;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Minimal session handle for bridge compatibility on Android.
/// Bridges check `Option<Arc<Session>>`; on Android we pass `None` to avoid
/// writing verbose raw frame dumps to flash storage unless explicitly enabled.
pub struct Session {
    dir: PathBuf,
}

impl Session {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn flow_logger(
        &self,
        subdir: &str,
        file_name: &str,
        label: impl Into<String>,
    ) -> Result<Arc<FlowLogger>> {
        FlowLogger::new(&self.dir, subdir, file_name, label).map(Arc::new)
    }
}
