//! Skynet GIS directed seed-generation tool.
//!
//! Generates fuzzer seeds tailored to configured Empire targets (mojo, gpu,
//! sandbox, etc.) using the native Rust seed generators in jcode-skynet-gis.

use super::{Tool, ToolContext, ToolOutput};
use anyhow::{Context, Result};
use async_trait::async_trait;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::{Value, json};

use jcode_skynet_gis::{GisHubConfig, SkynetGisHub};

pub struct SkynetSeedsTool {
    hub: SkynetGisHub,
}

impl SkynetSeedsTool {
    pub fn new() -> Self {
        let config = load_config().unwrap_or_else(|err| {
            crate::logging::warn(&format!(
                "failed to load skynet-gis config: {err}; using empty config"
            ));
            GisHubConfig {
                source_roots: Vec::new(),
                parallelism: 8,
                seed_generation: true,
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
struct SkynetSeedsInput {
    target: Option<String>,
    #[serde(default = "default_count")]
    count: usize,
    #[serde(default = "default_module")]
    module: String,
}

fn default_count() -> usize {
    10
}

fn default_module() -> String {
    "all".into()
}

#[async_trait]
impl Tool for SkynetSeedsTool {
    fn name(&self) -> &str {
        "skynet_generate_seeds"
    }

    fn description(&self) -> &str {
        "Generate directed fuzzer seeds for a target such as mojo, gpu, or sandbox. Use module='chrome_vrp', 'fuzz_director', or 'all'."
    }

    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "intent": super::intent_schema_property(),
                "target": {
                    "type": "string",
                    "description": "Target term (e.g. 'mojo', 'gpu'). If omitted, uses the first configured Empire primary target."
                },
                "count": {
                    "type": "integer",
                    "minimum": 1,
                    "maximum": 1000,
                    "default": 10,
                    "description": "Number of seeds to generate per target."
                },
                "module": {
                    "type": "string",
                    "enum": ["chrome_vrp", "fuzz_director", "all"],
                    "default": "all",
                    "description": "Which seed generator module to use."
                }
            }
        })
    }

    async fn execute(&self, input: Value, _ctx: ToolContext) -> Result<ToolOutput> {
        let params: SkynetSeedsInput = serde_json::from_value(input)?;
        let targets = if let Some(t) = params.target {
            vec![t]
        } else {
            self.hub.config().empire.primary_targets.clone()
        };

        if targets.is_empty() {
            anyhow::bail!("no target provided and no empire.primary_targets configured");
        }

        let engine = jcode_skynet_gis::seeds::SeedEngine::new();
        let mut all_seeds = Vec::new();

        for target in &targets {
            let seeds = match params.module.as_str() {
                "all" => engine.generate_all(target, params.count)?,
                other => engine.generate(other, target, params.count)?,
            };
            all_seeds.extend(seeds);
        }

        // Return base64-encoded bytes plus metadata so the tool is usable from
        // JSON-only callers.
        let encoded: Vec<Value> = all_seeds
            .iter()
            .map(|s| {
                json!({
                    "label": s.label,
                    "target": s.target,
                    "tags": s.tags,
                    "base64": STANDARD.encode(&s.bytes),
                    "size": s.bytes.len(),
                })
            })
            .collect();

        let count = encoded.len();
        Ok(ToolOutput::new(serde_json::to_string_pretty(&encoded)?)
            .with_title(format!("{} seeds generated", count))
            .with_metadata(json!({"seeds": encoded})))
    }
}

fn load_config() -> Result<GisHubConfig> {
    let config_path = dirs::home_dir()
        .map(|h| h.join(".jcode").join("config").join("skynet-gis.toml"))
        .filter(|p| p.exists());

    if let Some(path) = config_path {
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?;
        return toml::from_str(&text)
            .with_context(|| format!("parsing {}", path.display()));
    }

    Ok(GisHubConfig {
        source_roots: Vec::new(),
        parallelism: 8,
        seed_generation: true,
        modules: Vec::new(),
        scanner: Default::default(),
        empire: Default::default(),
    })
}
