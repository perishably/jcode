//! Skynet GIS module runner tool.
//!
//! Executes a named pluggable GIS module against a target. Modules are defined
//! in the `jcode-skynet-gis` crate and do not require changes to core JCODE.

use super::{Tool, ToolContext, ToolOutput};
use anyhow::Result;
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};

use jcode_skynet_gis::{GisHubConfig, SkynetGisHub};

pub struct SkynetRunModuleTool {
    hub: SkynetGisHub,
}

impl SkynetRunModuleTool {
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
struct SkynetRunModuleInput {
    module: String,
    target: Option<String>,
}

#[async_trait]
impl Tool for SkynetRunModuleTool {
    fn name(&self) -> &str {
        "skynet_run_module"
    }

    fn description(&self) -> &str {
        "Run a named Skynet GIS module against a target. Available modules include 'hunt_coordinator' and 'build_target'. Target defaults to the first configured Empire primary target."
    }

    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "intent": super::intent_schema_property(),
                "module": {
                    "type": "string",
                    "enum": ["hunt_coordinator", "build_target"],
                    "description": "Name of the GIS module to run."
                },
                "target": {
                    "type": "string",
                    "description": "Target term (e.g. 'mojo', 'gpu'). If omitted, uses the first configured Empire primary target."
                }
            },
            "required": ["module"]
        })
    }

    async fn execute(&self, input: Value, _ctx: ToolContext) -> Result<ToolOutput> {
        let params: SkynetRunModuleInput = serde_json::from_value(input)?;

        let target = match params.target {
            Some(t) => t,
            None => self
                .hub
                .config()
                .empire
                .primary_targets
                .first()
                .cloned()
                .unwrap_or_else(|| "mojo".into()),
        };

        let output = self.hub.run_module(&params.module, &target)?;

        let summary = json!({
            "module": output.module,
            "target": output.target,
            "summary": output.summary,
            "artifacts": output.artifacts,
        });

        Ok(ToolOutput::new(serde_json::to_string_pretty(&summary)?)
            .with_title(format!("{} module output", output.module))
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
