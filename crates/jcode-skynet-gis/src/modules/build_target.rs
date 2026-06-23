//! Build-target mapping module.
//!
//! Maps high-level target names (mojo, gpu, sandbox) to concrete Chromium
//! ninja labels and gn args that are useful for VRP / fuzzing workflows.

use super::{GisModule, ModuleContext, ModuleOutput};
use anyhow::Result;

pub struct BuildTargetModule;

impl GisModule for BuildTargetModule {
    fn name(&self) -> &str {
        "build_target"
    }

    fn run(&self, target: &str, _ctx: &ModuleContext) -> Result<ModuleOutput> {
        let target_lower = target.to_lowercase();

        let (ninja_labels, gn_args) = match target_lower.as_str() {
            "mojo" => (
                vec![
                    "mojo:mojo_public_bindings",
                    "mojo:mojo_public_system",
                    "services:network_service",
                ],
                vec!["is_debug=false", "symbol_level=1", "use_goma=false"],
            ),
            "gpu" => (
                vec![
                    "gpu:gpu",
                    "gpu:gpu_unittests",
                    "content/shell:content_shell",
                ],
                vec![
                    "is_debug=false",
                    "symbol_level=1",
                    "use_goma=false",
                    "enable_vulkan=true",
                ],
            ),
            "sandbox" => (
                vec![
                    "sandbox:sandbox",
                    "content/browser/sandbox:sandbox_tests",
                ],
                vec!["is_debug=false", "symbol_level=1", "use_goma=false"],
            ),
            "indexeddb" => (
                vec![
                    "content/browser:indexed_db_browsertests",
                    "third_party/blink/renderer/modules:indexeddb_tests",
                ],
                vec!["is_debug=false", "symbol_level=1", "use_goma=false"],
            ),
            "fsa" | "file_system_access" => (
                vec![
                    "third_party/blink/renderer/modules:filesystem_module",
                    "content/browser/file_system_access:file_system_access_browsertests",
                ],
                vec!["is_debug=false", "symbol_level=1", "use_goma=false"],
            ),
            _ => (
                vec!["chrome:chrome"],
                vec!["is_debug=false", "symbol_level=1", "use_goma=false"],
            ),
        };

        let mut artifacts = Vec::new();
        artifacts.push(format!("gn gen out/{target} --args='{}'", gn_args.join(" ")));
        for label in &ninja_labels {
            artifacts.push(format!("autoninja -C out/{target} {label}"));
        }

        let summary = format!(
            "Build plan for '{}': {} ninja targets",
            target,
            ninja_labels.len()
        );

        Ok(ModuleOutput {
            module: self.name().to_string(),
            target: target.to_string(),
            artifacts,
            summary,
        })
    }
}
