//! Skynet GIS MCP server.
//!
//! Exposes the Skynet GIS Hub tools over the Model Context Protocol (MCP) via
//! stdin/stdout JSON-RPC 2.0. This lets any MCP client (including JCODE itself)
//! call `skynet_scan_source`, `skynet_generate_seeds`, and
//! `skynet_preserve_crashes` without native JCODE integration.
//!
//! Usage:
//!   jcode-skynet-gis-mcp-server
//!
//! The server reads JSON-RPC messages from stdin and writes responses to
//! stdout. Configure it in your MCP client with transport type `stdio`.

use std::io::{BufRead, Write};

use anyhow::Result;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use jcode_skynet_gis::{GisHubConfig, SkynetGisHub};

/// JSON-RPC request
#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
struct JsonRpcRequest {
    jsonrpc: String,
    id: Option<u64>,
    method: String,
    #[serde(default)]
    params: Option<Value>,
}

/// JSON-RPC response
#[derive(Debug, Clone, Serialize)]
struct JsonRpcResponse {
    pub jsonrpc: &'static str,
    pub id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

#[derive(Debug, Clone, Serialize)]
struct JsonRpcError {
    pub code: i64,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

#[derive(Debug, Clone, Serialize)]
struct McpToolDef {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(rename = "inputSchema")]
    pub input_schema: Value,
}

#[tokio::main]
async fn main() -> Result<()> {
    let config = load_config()?;
    let hub = SkynetGisHub::from_config(config);
    let server = McpServer::new(hub);
    server.run().await
}

struct McpServer {
    hub: SkynetGisHub,
}

impl McpServer {
    fn new(hub: SkynetGisHub) -> Self {
        Self { hub }
    }

    async fn run(&self) -> Result<()> {
        let stdin = std::io::stdin();
        let mut stdout = std::io::stdout();

        for line in stdin.lock().lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            let request: JsonRpcRequest = match serde_json::from_str(&line) {
                Ok(r) => r,
                Err(err) => {
                    write_error(None, -32700, format!("parse error: {err}"))?;
                    continue;
                }
            };
            let response = self.handle(request).await;
            let json = serde_json::to_string(&response)?;
            stdout.write_all(json.as_bytes())?;
            stdout.write_all(b"\n")?;
            stdout.flush()?;
        }

        Ok(())
    }

    async fn handle(&self, req: JsonRpcRequest) -> JsonRpcResponse {
        let result = match req.method.as_str() {
            "initialize" => Ok(self.handle_initialize()),
            "tools/list" => Ok(self.handle_tools_list()),
            "tools/call" => self.handle_tool_call(req.params).await,
            _ => Err(JsonRpcError {
                code: -32601,
                message: format!("method not found: {}", req.method),
                data: None,
            }),
        };

        match result {
            Ok(result) => JsonRpcResponse {
                jsonrpc: "2.0",
                id: req.id,
                result: Some(result),
                error: None,
            },
            Err(error) => JsonRpcResponse {
                jsonrpc: "2.0",
                id: req.id,
                result: None,
                error: Some(error),
            },
        }
    }

    fn handle_initialize(&self) -> Value {
        json!({
            "protocolVersion": "2024-11-05",
            "capabilities": {
                "tools": { "listChanged": false }
            },
            "serverInfo": {
                "name": "skynet-gis-mcp-server",
                "version": env!("CARGO_PKG_VERSION")
            }
        })
    }

    fn handle_tools_list(&self) -> Value {
        let tools = vec![
            McpToolDef {
                name: "skynet_scan_source".to_string(),
                description: Some(
                    "Scan configured source roots for files relevant to a target.".to_string(),
                ),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "target": {
                            "type": "string",
                            "description": "Target term such as mojo, gpu, sandbox."
                        },
                        "top_k": {
                            "type": "integer",
                            "default": 20,
                            "description": "Maximum hits to return."
                        }
                    }
                }),
            },
            McpToolDef {
                name: "skynet_generate_seeds".to_string(),
                description: Some("Generate directed fuzzer seeds for a target.".to_string()),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "target": {
                            "type": "string",
                            "description": "Target term such as mojo, gpu, sandbox."
                        },
                        "count": {
                            "type": "integer",
                            "default": 10,
                            "description": "Seeds per generator."
                        },
                        "module": {
                            "type": "string",
                            "enum": ["chrome_vrp", "fuzz_director", "all"],
                            "default": "all"
                        }
                    }
                }),
            },
            McpToolDef {
                name: "skynet_preserve_crashes".to_string(),
                description: Some(
                    "Preserve crash artifacts from configured scan dirs.".to_string(),
                ),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "tags": {
                            "type": "array",
                            "items": { "type": "string" },
                            "description": "Extra tags to attach."
                        }
                    }
                }),
            },
        ];
        json!({ "tools": tools })
    }

    async fn handle_tool_call(&self, params: Option<Value>) -> Result<Value, JsonRpcError> {
        let params = params.ok_or_else(|| JsonRpcError {
            code: -32602,
            message: "missing params".to_string(),
            data: None,
        })?;
        let name = params
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or_else(|| JsonRpcError {
                code: -32602,
                message: "missing tool name".to_string(),
                data: None,
            })?;
        let args = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));

        match name {
            "skynet_scan_source" => {
                let target = args
                    .get("target")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let top_k = args
                    .get("top_k")
                    .and_then(|v| v.as_u64())
                    .map(|n| n as usize)
                    .unwrap_or(20);
                let hits = self
                    .hub
                    .scan_source_intel(target.as_deref())
                    .await
                    .map_err(|e| JsonRpcError {
                        code: -32000,
                        message: format!("scan failed: {e}"),
                        data: None,
                    })?;
                let top = hits.into_iter().take(top_k).collect::<Vec<_>>();
                let text = serde_json::to_string_pretty(&top).unwrap();
                Ok(json!({ "content": [{ "type": "text", "text": text }] }))
            }
            "skynet_generate_seeds" => {
                let target = args
                    .get("target")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let count = args
                    .get("count")
                    .and_then(|v| v.as_u64())
                    .map(|n| n as usize)
                    .unwrap_or(10);
                let module = args
                    .get("module")
                    .and_then(|v| v.as_str())
                    .unwrap_or("all")
                    .to_string();

                let engine = jcode_skynet_gis::seeds::SeedEngine::new();
                let seeds = match module.as_str() {
                    "all" => engine.generate_all(&target, count),
                    other => engine.generate(other, &target, count),
                }
                .map_err(|e| JsonRpcError {
                    code: -32000,
                    message: format!("seed generation failed: {e}"),
                    data: None,
                })?;

                let encoded: Vec<Value> = seeds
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
                let text = serde_json::to_string_pretty(&encoded).unwrap();
                Ok(json!({ "content": [{ "type": "text", "text": text }] }))
            }
            "skynet_preserve_crashes" => {
                let extra_tags: Vec<String> = args
                    .get("tags")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                let report =
                    self.hub
                        .preserve_crashes(&extra_tags)
                        .await
                        .map_err(|e| JsonRpcError {
                            code: -32000,
                            message: format!("preserve failed: {e}"),
                            data: None,
                        })?;
                let summary = json!({
                    "archive_dir": report.archive_dir,
                    "preserved_count": report.preserved.len(),
                    "total_bytes": report.total_bytes(),
                });
                let text = serde_json::to_string_pretty(&summary).unwrap();
                Ok(json!({ "content": [{ "type": "text", "text": text }] }))
            }
            _ => Err(JsonRpcError {
                code: -32602,
                message: format!("unknown tool: {name}"),
                data: None,
            }),
        }
    }
}

fn write_error(id: Option<u64>, code: i64, message: String) -> Result<()> {
    let resp = JsonRpcResponse {
        jsonrpc: "2.0",
        id,
        result: None,
        error: Some(JsonRpcError {
            code,
            message,
            data: None,
        }),
    };
    let mut stdout = std::io::stdout();
    stdout.write_all(serde_json::to_string(&resp)?.as_bytes())?;
    stdout.write_all(b"\n")?;
    stdout.flush()?;
    Ok(())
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
        seed_generation: true,
        modules: Vec::new(),
        scanner: Default::default(),
        empire: Default::default(),
    })
}
