//! Crash preservation workflow.
//!
//! Collects crash dumps, fuzzer crash files, logs, and related artifacts from
//! hunt/test runs and copies them into a safe, tagged archive directory. This
//! is especially useful when running inside throwaway VMs (Hyper-V / LAB02)
//! where the original working directory may be wiped.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// Config section for crash preservation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreservationConfig {
    /// Directories to scan for crash artifacts.
    #[serde(default)]
    pub scan_dirs: Vec<PathBuf>,

    /// Where to copy preserved artifacts.
    #[serde(default)]
    pub archive_dir: Option<PathBuf>,

    /// Filename globs that identify crash artifacts.
    #[serde(default = "default_crash_globs")]
    pub globs: Vec<String>,

    /// Additional file extensions to treat as crash artifacts.
    #[serde(default = "default_crash_extensions")]
    pub extensions: Vec<String>,

    /// Maximum single-file size to copy (bytes).
    #[serde(default = "default_max_file_size")]
    pub max_file_size: u64,

    /// Whether to include nearby log files in the same directory.
    #[serde(default)]
    pub include_adjacent_logs: bool,
}

impl Default for PreservationConfig {
    fn default() -> Self {
        Self {
            scan_dirs: Vec::new(),
            archive_dir: None,
            globs: default_crash_globs(),
            extensions: default_crash_extensions(),
            max_file_size: default_max_file_size(),
            include_adjacent_logs: true,
        }
    }
}

fn default_crash_globs() -> Vec<String> {
    vec![
        "*crash*".into(),
        "*fuzz*".into(),
        "*minidump*".into(),
        "*core.*".into(),
        "* assertion *".into(),
    ]
}

fn default_crash_extensions() -> Vec<String> {
    vec![
        "dmp".into(),
        "mdmp".into(),
        "core".into(),
        "crash".into(),
    ]
}

fn default_max_file_size() -> u64 {
    256 * 1024 * 1024 // 256 MiB
}

impl PreservationConfig {
    pub fn archive_dir(&self) -> PathBuf {
        self.archive_dir
            .clone()
            .unwrap_or_else(|| dirs::home_dir().unwrap_or_default().join("skynet_crashes"))
    }
}

/// A preserved crash artifact.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreservedArtifact {
    pub original_path: PathBuf,
    pub archived_path: PathBuf,
    pub size: u64,
    pub tags: Vec<String>,
}

/// Crash preservation runner.
pub struct CrashPreserver {
    config: PreservationConfig,
}

impl CrashPreserver {
    pub fn new(config: PreservationConfig) -> Self {
        Self { config }
    }

    /// Scan configured directories and preserve any crash artifacts found.
    pub async fn preserve(&self, tags: &[String]) -> Result<PreservationReport> {
        let archive_dir = self.config.archive_dir();
        tokio::fs::create_dir_all(&archive_dir)
            .await
            .with_context(|| format!("creating archive dir {}", archive_dir.display()))?;

        let artifacts = self.collect_artifacts().await?;
        let mut preserved = Vec::with_capacity(artifacts.len());

        for artifact in artifacts {
            match self
                .preserve_one(&artifact, &archive_dir, tags)
                .await
            {
                Ok(p) => preserved.push(p),
                Err(err) => {
                    tracing::warn!(
                        "failed to preserve {}: {}",
                        artifact.display(),
                        err
                    );
                }
            }
        }

        let report = PreservationReport {
            archive_dir,
            preserved,
            tags: tags.to_vec(),
        };

        // Write a metadata file describing the batch.
        let meta_path = report.batch_metadata_path();
        let meta_json = serde_json::to_string_pretty(&report)?;
        tokio::fs::write(&meta_path, meta_json)
            .await
            .with_context(|| format!("writing metadata {}", meta_path.display()))?;

        Ok(report)
    }

    async fn collect_artifacts(&self) -> Result<Vec<PathBuf>> {
        let mut found = Vec::new();
        let mut seen = HashSet::new();

        for scan_dir in &self.config.scan_dirs {
            if !scan_dir.exists() {
                tracing::warn!("crash scan dir does not exist: {}", scan_dir.display());
                continue;
            }
            Self::collect_in_dir(scan_dir, &self.config, &mut found, &mut seen)?;
        }

        Ok(found)
    }

    fn collect_in_dir(
        dir: &Path,
        config: &PreservationConfig,
        out: &mut Vec<PathBuf>,
        seen: &mut HashSet<PathBuf>,
    ) -> Result<()> {
        let glob_set: Vec<glob::Pattern> = config
            .globs
            .iter()
            .filter_map(|g| glob::Pattern::new(g).ok())
            .collect();
        let ext_set: HashSet<String> = config.extensions.iter().cloned().collect();

        for entry in walkdir::WalkDir::new(dir)
            .max_depth(4)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path().to_path_buf();
            if !seen.insert(path.clone()) {
                continue;
            }

            let metadata = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            if metadata.len() > config.max_file_size {
                continue;
            }

            let is_match = Self::is_crash_artifact(&path, &glob_set, &ext_set);
            let is_adjacent_log = config.include_adjacent_logs
                && Self::is_adjacent_log(&path, dir, &glob_set);

            if is_match || is_adjacent_log {
                out.push(path);
            }
        }

        Ok(())
    }

    fn is_crash_artifact(
        path: &Path,
        glob_set: &[glob::Pattern],
        ext_set: &HashSet<String>,
    ) -> bool {
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default();
        if glob_set.iter().any(|p| p.matches(&name)) {
            return true;
        }
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            if ext_set.contains(&ext.to_lowercase()) {
                return true;
            }
        }
        false
    }

    fn is_adjacent_log(path: &Path, scan_dir: &Path, globs: &[glob::Pattern]) -> bool {
        // Include .log / .txt files that sit in the same directory as a crash
        // artifact, so reproduction context is preserved.
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_lowercase();
        if !matches!(ext.as_str(), "log" | "txt" | "json" | "jsonl") {
            return false;
        }
        let parent = match path.parent() {
            Some(p) => p,
            None => return false,
        };
        if parent == scan_dir {
            return false;
        }
        // Only include if a sibling matches a crash glob.
        std::fs::read_dir(parent)
            .map(|entries| {
                entries.filter_map(|e| e.ok()).any(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    globs.iter().any(|p| p.matches(&name))
                })
            })
            .unwrap_or(false)
    }

    async fn preserve_one(
        &self,
        src: &Path,
        archive_dir: &Path,
        tags: &[String],
    ) -> Result<PreservedArtifact> {
        let metadata = tokio::fs::metadata(src)
            .await
            .with_context(|| format!("reading metadata for {}", src.display()))?;
        let size = metadata.len();

        // Build a deterministic archive name: <timestamp>_<original_name>
        let ts = chrono::Utc::now().format("%Y%m%d_%H%M%S");
        let original_name = src
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "unknown".into());
        let archived_name = format!("{}_{}", ts, original_name);
        let dest = archive_dir.join(&archived_name);

        tokio::fs::copy(src, &dest)
            .await
            .with_context(|| format!("copying {} to {}", src.display(), dest.display()))?;

        Ok(PreservedArtifact {
            original_path: src.to_path_buf(),
            archived_path: dest,
            size,
            tags: tags.to_vec(),
        })
    }
}

/// Summary of a preservation run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreservationReport {
    pub archive_dir: PathBuf,
    pub preserved: Vec<PreservedArtifact>,
    pub tags: Vec<String>,
}

impl PreservationReport {
    pub fn batch_metadata_path(&self) -> PathBuf {
        let ts = chrono::Utc::now().format("%Y%m%d_%H%M%S");
        self.archive_dir.join(format!("batch_{}.json", ts))
    }

    pub fn total_bytes(&self) -> u64 {
        self.preserved.iter().map(|p| p.size).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn preserves_crash_files() {
        let tmp = tempfile::tempdir().unwrap();
        let scan_dir = tmp.path().join("scans");
        let archive_dir = tmp.path().join("archive");
        std::fs::create_dir_all(&scan_dir).unwrap();

        let crash_file = scan_dir.join("crash-mojo-123.dmp");
        std::fs::write(&crash_file, b"fake dump").unwrap();

        let config = PreservationConfig {
            scan_dirs: vec![scan_dir],
            archive_dir: Some(archive_dir.clone()),
            ..Default::default()
        };
        let preserver = CrashPreserver::new(config);
        let report = preserver.preserve(&["mojo".into()]).await.unwrap();

        assert_eq!(report.preserved.len(), 1);
        assert!(report.preserved[0].archived_path.exists());
        assert_eq!(report.preserved[0].size, 9);
        assert!(archive_dir.exists());
    }
}
