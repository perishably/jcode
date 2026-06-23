//! Skynet GIS Hub
//!
//! Customizable, high-performance "General Intelligence Swarm" / Empire hunting hub
//! integrated into JCODE.
//!
//! Design goals (for upstream contributions and Empire use):
//! - Extremely customizable via TOML config
//! - Pluggable "GIS" modules (source intel, seed gen, crash analysis, parallel hunts)
//! - Fast native Rust implementations (replaces/augments Python skynet_* scripts)
//! - Easy to extend: add new modules without touching core JCODE
//! - Tight integration with JCODE swarm, memory, MCP, and tools
//!
//! Usage from JCODE config (mcp.json or future native):
//!   The hub can be loaded as tools or as an MCP provider.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

pub mod crash_preservation;
pub mod modules;
pub mod seeds;

/// Top-level configurable hub.
/// This is the "member" you enhance for Empire workflows.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GisHubConfig {
    /// Root directories to treat as intelligence sources (e.g. Chromium trees)
    pub source_roots: Vec<PathBuf>,

    /// Max parallel workers for scans/hunts
    #[serde(default = "default_parallelism")]
    pub parallelism: usize,

    /// Enable directed seed generation for fuzzers
    #[serde(default)]
    pub seed_generation: bool,

    /// Custom modules to load (extensibility point)
    #[serde(default)]
    pub modules: Vec<String>,

    /// Scanner tuning (extensions, content-scan depth, etc.)
    #[serde(default)]
    pub scanner: ScannerConfig,

    /// Empire / Skynet specific tuning
    #[serde(default)]
    pub empire: EmpireConfig,
}

fn default_parallelism() -> usize {
    8
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EmpireConfig {
    /// Target for Chrome VRP / hunting (e.g. "mojo", "gpu", "sandbox")
    pub primary_targets: Vec<String>,

    /// Preserve crash data for later analysis (Hyper-V safe)
    #[serde(default)]
    pub preserve_crashes: bool,

    /// Crash preservation tuning.
    #[serde(default)]
    pub preservation: crash_preservation::PreservationConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScannerConfig {
    /// File extensions worth scanning.
    #[serde(default = "default_extensions")]
    pub extensions: Vec<String>,

    /// How many bytes to read from the start of a file when doing content scans.
    #[serde(default = "default_content_scan_max_bytes")]
    pub content_scan_max_bytes: usize,

    /// Whether term matching is case-sensitive.
    #[serde(default)]
    pub case_sensitive: bool,
}

impl Default for ScannerConfig {
    fn default() -> Self {
        Self {
            extensions: default_extensions(),
            content_scan_max_bytes: default_content_scan_max_bytes(),
            case_sensitive: false,
        }
    }
}

fn default_extensions() -> Vec<String> {
    vec![
        "cc".into(),
        "cpp".into(),
        "cxx".into(),
        "h".into(),
        "hh".into(),
        "hpp".into(),
        "rs".into(),
        "py".into(),
        "js".into(),
        "ts".into(),
        "java".into(),
        "go".into(),
    ]
}

fn default_content_scan_max_bytes() -> usize {
    8 * 1024
}

/// A single source-intelligence hit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceHit {
    pub path: PathBuf,
    pub score: f32,
    pub matched_terms: Vec<String>,
    pub kind: HitKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum HitKind {
    /// Matched because the filename contained a target term.
    Filename,
    /// Matched because a directory/path segment contained a target term.
    PathSegment,
    /// Matched because file contents contained a target term.
    Content,
}

/// The main Skynet GIS Hub.
/// Instantiate from config, then call high-level operations.
pub struct SkynetGisHub {
    config: GisHubConfig,
}

impl SkynetGisHub {
    pub fn from_config(config: GisHubConfig) -> Self {
        Self { config }
    }

    pub fn config(&self) -> &GisHubConfig {
        &self.config
    }

    /// Preserve crash artifacts found in configured scan directories.
    pub async fn preserve_crashes(
        &self,
        extra_tags: &[String],
    ) -> Result<crash_preservation::PreservationReport> {
        let mut tags = self.config.empire.primary_targets.clone();
        tags.extend_from_slice(extra_tags);
        let preserver =
            crash_preservation::CrashPreserver::new(self.config.empire.preservation.clone());
        preserver.preserve(&tags).await
    }

    /// Run a named GIS module against a target.
    pub fn run_module(&self, name: &str, target: &str) -> Result<modules::ModuleOutput> {
        let registry = modules::ModuleRegistry::new();
        let ctx = modules::ModuleContext {
            config: &self.config,
        };
        registry.run(name, target, &ctx)
    }

    /// Run every GIS module against a target.
    pub fn run_all_modules(&self, target: &str) -> Vec<Result<modules::ModuleOutput>> {
        let registry = modules::ModuleRegistry::new();
        let ctx = modules::ModuleContext {
            config: &self.config,
        };
        registry.run_all(target, &ctx)
    }

    /// High level: fast recursive source intelligence scan.
    ///
    /// Walks every configured `source_root` in parallel, looking for files whose
    /// path or contents match the target terms. If `target` is provided it is
    /// used in addition to the configured `empire.primary_targets`.
    ///
    /// Optimized for huge trees (Chromium-scale): uses `walkdir` inside
    /// `tokio::task::spawn_blocking` and only reads the first
    /// `scanner.content_scan_max_bytes` bytes of files that did not already
    /// match by path.
    pub async fn scan_source_intel(&self, target: Option<&str>) -> Result<Vec<SourceHit>> {
        let terms = build_terms(target, &self.config.empire.primary_targets);
        if terms.is_empty() {
            anyhow::bail!("no target terms supplied; pass a target or set empire.primary_targets");
        }

        let extensions: HashSet<String> = self
            .config
            .scanner
            .extensions
            .iter()
            .map(|e| e.trim_start_matches('.').to_lowercase())
            .collect();

        let roots: Vec<PathBuf> = self.config.source_roots.clone();
        let max_bytes = self.config.scanner.content_scan_max_bytes;
        let case_sensitive = self.config.scanner.case_sensitive;
        let parallelism = self.config.parallelism.max(1);

        tracing::info!(
            "SkynetGIS: scanning {:?} for terms {:?} with parallelism {}",
            roots,
            terms,
            parallelism
        );

        // Limit in-flight blocking scans to `parallelism`.
        let semaphore = std::sync::Arc::new(tokio::sync::Semaphore::new(parallelism));
        let mut handles = Vec::with_capacity(roots.len());

        for root in roots {
            if !root.exists() {
                tracing::warn!("source root does not exist: {}", root.display());
                continue;
            }
            let terms = terms.clone();
            let extensions = extensions.clone();
            let permit = semaphore.clone().acquire_owned().await?;
            handles.push(tokio::task::spawn_blocking(move || {
                let _permit = permit; // hold permit for duration of scan
                scan_root(&root, &terms, &extensions, max_bytes, case_sensitive)
            }));
        }

        let mut all_hits = Vec::new();
        for handle in handles {
            let hits = handle.await?;
            all_hits.extend(hits);
        }

        // Sort by descending score so the most relevant hits come first.
        all_hits.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap());
        tracing::info!("SkynetGIS: found {} hits", all_hits.len());
        Ok(all_hits)
    }

    /// Generate directed seeds for fuzzers (Rust port / enhancement of skynet_seed_gen).
    ///
    /// If `seed_generation` is enabled in the config, generates seeds for every
    /// configured Empire target across all registered seed-generator modules.
    pub async fn generate_seeds(&self, count: usize) -> Result<Vec<Vec<u8>>> {
        if !self.config.seed_generation {
            anyhow::bail!("seed_generation is disabled in GisHubConfig");
        }

        let engine = seeds::SeedEngine::new();
        let mut all_bytes = Vec::new();

        for target in &self.config.empire.primary_targets {
            let seeds = engine.generate_all(target, count)?;
            tracing::info!(
                "SkynetGIS: generated {} seeds for target '{}'",
                seeds.len(),
                target
            );
            all_bytes.extend(seeds.into_iter().map(|s| s.bytes));
        }

        Ok(all_bytes)
    }

    /// Example extensible hook for new "GIS" modules.
    pub fn load_custom_module(&self, name: &str) {
        if self.config.modules.contains(&name.to_string()) {
            tracing::info!("Loading custom GIS module: {}", name);
            // Future: dynamic registration or plugin loading.
        }
    }
}

fn build_terms(target: Option<&str>, primary: &[String]) -> Vec<String> {
    let mut set: HashSet<String> = HashSet::new();
    if let Some(t) = target {
        set.insert(normalize(t));
    }
    for t in primary {
        set.insert(normalize(t));
    }
    set.into_iter().collect()
}

fn normalize(s: &str) -> String {
    s.to_lowercase()
}

fn scan_root(
    root: &Path,
    terms: &[String],
    extensions: &HashSet<String>,
    max_bytes: usize,
    case_sensitive: bool,
) -> Vec<SourceHit> {
    let mut hits = Vec::new();

    let walker = walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok());

    for entry in walker {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if !extensions.contains(&ext.to_lowercase()) {
            continue;
        }

        if let Some(hit) = inspect_file(path, terms, max_bytes, case_sensitive) {
            hits.push(hit);
        }
    }

    hits
}

fn inspect_file(
    path: &Path,
    terms: &[String],
    max_bytes: usize,
    case_sensitive: bool,
) -> Option<SourceHit> {
    let path_str = path.to_string_lossy();
    let haystack = if case_sensitive {
        path_str.to_string()
    } else {
        path_str.to_lowercase()
    };

    let mut matched_terms = Vec::new();
    let mut score: f32 = 0.0;
    let mut kind = HitKind::PathSegment;

    // Filename match is strongest signal.
    let file_name = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let file_name_cmp = if case_sensitive {
        file_name.clone()
    } else {
        file_name.to_lowercase()
    };

    for term in terms {
        if file_name_cmp.contains(term) {
            if !matched_terms.contains(term) {
                matched_terms.push(term.clone());
            }
            score += 3.0;
            kind = HitKind::Filename;
        } else if haystack.contains(term) {
            if !matched_terms.contains(term) {
                matched_terms.push(term.clone());
            }
            score += 1.0;
        }
    }

    if !matched_terms.is_empty() {
        // Boost score slightly for multiple term matches.
        score *= 1.0 + (matched_terms.len() as f32 - 1.0) * 0.2;
        return Some(SourceHit {
            path: path.to_path_buf(),
            score,
            matched_terms,
            kind,
        });
    }

    // No path match: do a cheap content scan of the first `max_bytes`.
    let content_match = match scan_file_content(path, terms, max_bytes, case_sensitive) {
        Ok(Some(term)) => term,
        Ok(None) => return None,
        Err(err) => {
            tracing::debug!("failed to read {}: {}", path.display(), err);
            return None;
        }
    };

    Some(SourceHit {
        path: path.to_path_buf(),
        score: 0.8,
        matched_terms: vec![content_match],
        kind: HitKind::Content,
    })
}

fn scan_file_content(
    path: &Path,
    terms: &[String],
    max_bytes: usize,
    case_sensitive: bool,
) -> Result<Option<String>> {
    use std::io::Read;

    let file = std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mut limited = file.take(max_bytes as u64);
    let mut buf = Vec::with_capacity(max_bytes);
    limited.read_to_end(&mut buf)?;

    // Best-effort UTF-8; if the file is binary we still search the raw bytes
    // using lowercase ASCII transformation, which works well enough for source.
    let text = if case_sensitive {
        String::from_utf8_lossy(&buf).to_string()
    } else {
        String::from_utf8_lossy(&buf).to_lowercase()
    };

    for term in terms {
        if text.contains(term) {
            return Ok(Some(term.clone()));
        }
    }
    Ok(None)
}

/// Example tool definition (integrates with JCODE tool system / MCP).
/// Add more in a real implementation and register via Registry.
pub fn skynet_gis_tools() -> Vec<String> {
    vec![
        "skynet_scan_source".into(),
        "skynet_generate_seeds".into(),
        "skynet_hunt_coordinator".into(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn config_roundtrips() {
        let cfg = GisHubConfig {
            source_roots: vec!["L:\\chromium\\src".into()],
            parallelism: 16,
            seed_generation: true,
            modules: vec!["chrome_vrp".into()],
            scanner: ScannerConfig::default(),
            empire: EmpireConfig {
                primary_targets: vec!["mojo".into(), "gpu".into()],
                preserve_crashes: true,
                preservation: crash_preservation::PreservationConfig::default(),
            },
        };
        let toml = toml::to_string(&cfg).unwrap();
        let back: GisHubConfig = toml::from_str(&toml).unwrap();
        assert_eq!(back.parallelism, 16);
        assert!(!back.scanner.extensions.is_empty());
    }

    #[tokio::test]
    async fn scan_finds_filename_and_content_hits() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        // Filename hit.
        let mut f1 = std::fs::File::create(root.join("mojo_binding.cc")).unwrap();
        writeln!(f1, "// unrelated").unwrap();

        // Content hit.
        let mut f2 = std::fs::File::create(root.join("some_service.cc")).unwrap();
        writeln!(f2, "// this file talks about the sandbox").unwrap();

        // Should be ignored (wrong extension).
        std::fs::File::create(root.join("readme.txt")).unwrap();

        let cfg = GisHubConfig {
            source_roots: vec![root.to_path_buf()],
            parallelism: 2,
            seed_generation: false,
            modules: vec![],
            scanner: ScannerConfig::default(),
            empire: EmpireConfig {
                primary_targets: vec!["mojo".into(), "sandbox".into()],
                preserve_crashes: false,
                preservation: crash_preservation::PreservationConfig::default(),
            },
        };
        let hub = SkynetGisHub::from_config(cfg);
        let hits = hub.scan_source_intel(None).await.unwrap();

        assert_eq!(hits.len(), 2, "expected two hits, got {:?}", hits);
        assert!(
            hits.iter()
                .any(|h| h.path.file_stem().unwrap() == "mojo_binding")
        );
        assert!(
            hits.iter()
                .any(|h| h.path.file_stem().unwrap() == "some_service")
        );
    }

    #[tokio::test]
    async fn scan_real_chromium_mojo_gpu() {
        // Integration smoke test against actual Chromium source trees on this
        // machine. Skipped if the directories do not exist.
        let chromium = std::path::PathBuf::from("L:\\chromium\\src");
        if !chromium.exists() {
            return;
        }
        let mojo = chromium.join("mojo");
        let gpu = chromium.join("gpu");
        if !mojo.exists() || !gpu.exists() {
            return;
        }

        let cfg = GisHubConfig {
            source_roots: vec![mojo, gpu],
            parallelism: 8,
            seed_generation: false,
            modules: vec![],
            scanner: ScannerConfig::default(),
            empire: EmpireConfig {
                primary_targets: vec!["mojo".into(), "gpu".into()],
                preserve_crashes: false,
                preservation: crash_preservation::PreservationConfig::default(),
            },
        };
        let hub = SkynetGisHub::from_config(cfg);
        let hits = hub.scan_source_intel(None).await.unwrap();

        assert!(!hits.is_empty(), "expected hits in chromium mojo/gpu trees");
        // The most relevant hits should be ranked first.
        assert!(hits[0].score > 0.0);
        assert!(
            hits.iter()
                .any(|h| h.path.to_string_lossy().contains("mojo")),
            "expected at least one mojo path"
        );
    }
}
