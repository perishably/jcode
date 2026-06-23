//! Hunt coordinator module.
//!
//! Orchestrates a multi-step hunt for a target: suggests source roots,
//! seed generators, and build labels that are likely to be relevant.

use super::{GisModule, ModuleContext, ModuleOutput};
use anyhow::Result;

pub struct HuntCoordinatorModule;

impl GisModule for HuntCoordinatorModule {
    fn name(&self) -> &str {
        "hunt_coordinator"
    }

    fn run(&self, target: &str, ctx: &ModuleContext) -> Result<ModuleOutput> {
        let target_lower = target.to_lowercase();

        // Heuristic source-root recommendations for well-known Chrome targets.
        let source_hints = match target_lower.as_str() {
            "mojo" => vec!["//mojo", "//services", "//content/public"],
            "gpu" => vec!["//gpu", "//ui/gl", "//content/browser/gpu"],
            "sandbox" => vec!["//sandbox", "//content/browser/sandbox"],
            "indexeddb" => vec![
                "//content/browser/indexed_db",
                "//third_party/blink/renderer/modules/indexeddb",
            ],
            "fsa" | "file_system_access" => vec![
                "//third_party/blink/renderer/modules/filesystem",
                "//storage/browser/file_system",
            ],
            _ => vec!["//chrome", "//content", "//components"],
        };

        // Heuristic seed-generator recommendations.
        let seed_hints = match target_lower.as_str() {
            "mojo" => vec!["chrome_vrp"],
            "gpu" => vec!["chrome_vrp", "fuzz_director"],
            "sandbox" => vec!["chrome_vrp"],
            _ => vec!["fuzz_director"],
        };

        let summary = format!(
            "Hunt plan for '{}': scan {} source roots, generate seeds with {:?}",
            target,
            source_hints.len(),
            seed_hints
        );

        let mut artifacts = Vec::new();
        artifacts.extend(source_hints.iter().map(|s| s.to_string()));
        artifacts.extend(
            ctx.config
                .source_roots
                .iter()
                .map(|p| p.to_string_lossy().to_string()),
        );

        Ok(ModuleOutput {
            module: self.name().to_string(),
            target: target.to_string(),
            artifacts,
            summary,
        })
    }
}
