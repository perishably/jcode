//! Skynet GIS source-intelligence scan tool.
//!
//! Scans configured source roots (e.g. Chromium trees) for files relevant to a
//! target such as "mojo", "gpu", "sandbox", etc.

use super::{Tool, ToolContext, ToolOutput};
use anyhow::{Context, Result};
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};

use jcode_skynet_gis::{GisHubConfig, SkynetGisHub};

pub struct SkynetScanTool {
    hub: SkynetGisHub,
}

impl SkynetScanTool {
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
struct SkynetScanInput {
    target: Option<String>,
    #[serde(default = "default_top_k")]
    top_k: usize,
}

fn default_top_k() -> usize {
    20
}

#[async_trait]
impl Tool for SkynetScanTool {
    fn name(&self) -> &str {
        "skynet_scan_source"
    }

    fn description(&self) -> &str {
        "Scan configured source roots (e.g. Chromium trees) for files relevant to a target such as mojo, gpu, sandbox, indexeddb, or fsa. Returns the most relevant file paths with match metadata."
    }

    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "intent": super::intent_schema_property(),
                "target": {
                    "type": "string",
                    "description": "Target term to hunt for (e.g. 'mojo', 'gpu', 'sandbox'). If omitted, uses the configured Empire primary targets."
                },
                "top_k": {
                    "type": "integer",
                    "minimum": 1,
                    "maximum": 1000,
                    "default": 20,
                    "description": "Maximum number of hits to return."
                }
            }
        })
    }

    async fn execute(&self, input: Value, _ctx: ToolContext) -> Result<ToolOutput> {
        let params: SkynetScanInput = serde_json::from_value(input)?;
        let hits = self.hub.scan_source_intel(params.target.as_deref()).await?;

        let top = hits.into_iter().take(params.top_k).collect::<Vec<_>>();
        let count = top.len();

        Ok(ToolOutput::new(serde_json::to_string_pretty(&top)?)
            .with_title(format!("{} source hits", count))
            .with_metadata(json!({"hits": top})))
    }
}

fn load_config() -> Result<GisHubConfig> {
    // Prefer a user config next to the JCODE config directory.
    let config_path = dirs::home_dir()
        .map(|h| h.join(".jcode").join("config").join("skynet-gis.toml"))
        .filter(|p| p.exists());

    if let Some(path) = config_path {
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?;
        return toml::from_str(&text)
            .with_context(|| format!("parsing {}", path.display()));
    }

    // Fallback: empty config that will at least not crash; tool calls without
    // configured source_roots will return a clear error from the hub.
    Ok(GisHubConfig {
        source_roots: Vec::new(),
        parallelism: 8,
        seed_generation: false,
        modules: Vec::new(),
        scanner: Default::default(),
        empire: Default::default(),
    })
}
