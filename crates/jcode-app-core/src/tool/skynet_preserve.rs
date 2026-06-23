//! Skynet GIS crash-preservation tool.
//!
//! Scans configured directories for crash dumps, fuzzer crash files, and
//! adjacent logs, then copies them into a safe archive directory. Designed for
//! Hyper-V / LAB02 workflows where the original working tree may be ephemeral.

use super::{Tool, ToolContext, ToolOutput};
use anyhow::Result;
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};

use jcode_skynet_gis::{GisHubConfig, SkynetGisHub};

pub struct SkynetPreserveTool {
    hub: SkynetGisHub,
}

impl SkynetPreserveTool {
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

#[derive(Deserialize)]
struct SkynetPreserveInput {
    #[serde(default)]
    tags: Vec<String>,
}

#[async_trait]
impl Tool for SkynetPreserveTool {
    fn name(&self) -> &str {
        "skynet_preserve_crashes"
    }

    fn description(&self) -> &str {
        "Preserve crash dumps, fuzzer crash files, and adjacent logs from configured scan directories into a safe archive. Useful when running inside ephemeral VMs."
    }

    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "intent": super::intent_schema_property(),
                "tags": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Extra tags to attach to the preserved artifacts."
                }
            }
        })
    }

    async fn execute(&self, input: Value, _ctx: ToolContext) -> Result<ToolOutput> {
        let params: SkynetPreserveInput = serde_json::from_value(input)?;
        let report = self.hub.preserve_crashes(&params.tags).await?;

        let summary = json!({
            "archive_dir": report.archive_dir,
            "preserved_count": report.preserved.len(),
            "total_bytes": report.total_bytes(),
            "tags": report.tags,
            "artifacts": report.preserved,
        });

        Ok(ToolOutput::new(serde_json::to_string_pretty(&summary)?)
            .with_title(format!("{} crashes preserved", report.preserved.len()))
            .with_metadata(summary))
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
