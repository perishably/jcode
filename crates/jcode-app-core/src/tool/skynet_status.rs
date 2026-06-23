//! Skynet GIS status tool.
//!
//! Reports the current hub configuration, available modules, and registered
//! native tools. Useful for verifying that the `skynet-gis` feature is active
//! and that the config file is loaded correctly.

use super::{Tool, ToolContext, ToolOutput};
use anyhow::Result;
use async_trait::async_trait;
use serde_json::{Value, json};

use jcode_skynet_gis::{GisHubConfig, SkynetGisHub};

pub struct SkynetStatusTool {
    hub: SkynetGisHub,
}

impl SkynetStatusTool {
    pub fn new() -> Self {
        let config = load_config().unwrap_or_else(|err| {
            crate::logging::warn(&format!(
                "failed to load skynet-gis config: {err}; using empty config"
            ));
            GisHubConfig {
                source_roots: Vec::new(),
                parallelism: 8,
                seed_generation: false,
                modules: Vec::new(),
                scanner: Default::default(),
                empire: Default::default(),
            }
        });
        Self {
            hub: SkynetGisHub::from_config(config),
        }
    }
}

#[async_trait]
impl Tool for SkynetStatusTool {
    fn name(&self) -> &str {
        "skynet_status"
    }

    fn description(&self) -> &str {
        "Report the current Skynet GIS hub status: loaded config, source roots, primary targets, available modules, and registered tools."
    }

    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "intent": super::intent_schema_property()
            }
        })
    }

    async fn execute(&self, _input: Value, _ctx: ToolContext) -> Result<ToolOutput> {
        let cfg = self.hub.config();
        let modules = jcode_skynet_gis::modules::builtin_module_names();

        let status = json!({
            "active": true,
            "source_roots": cfg.source_roots,
            "parallelism": cfg.parallelism,
            "seed_generation": cfg.seed_generation,
            "primary_targets": cfg.empire.primary_targets,
            "preserve_crashes": cfg.empire.preserve_crashes,
            "preservation_archive_dir": cfg.empire.preservation.archive_dir,
            "available_modules": modules,
            "registered_native_tools": [
                "skynet_scan_source",
                "skynet_generate_seeds",
                "skynet_preserve_crashes",
                "skynet_status",
                "skynet_run_module"
            ]
        });

        Ok(ToolOutput::new(serde_json::to_string_pretty(&status)?)
            .with_title("Skynet GIS hub status")
            .with_metadata(status))
    }
}

fn load_config() -> Result<GisHubConfig> {
    let config_path = dirs::home_dir()
        .map(|h| h.join(".jcode").join("config").join("skynet-gis.toml"))
        .filter(|p| p.exists());

    if let Some(path) = config_path {
        let text = std::fs::read_to_string(&path)?;
        return toml::from_str(&text).map_err(Into::into);
    }

    Ok(GisHubConfig {
        source_roots: Vec::new(),
        parallelism: 8,
        seed_generation: false,
        modules: Vec::new(),
        scanner: Default::default(),
        empire: Default::default(),
    })
}
