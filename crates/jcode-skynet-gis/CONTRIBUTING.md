# Contributing to jcode-skynet-gis

This crate is the optional, feature-gated "Skynet GIS" extension for JCODE. Contributions are welcome, especially from Empire workflows that need native Rust replacements for Python `skynet_*` helpers.

## Design principles

1. **Optional**. Everything lives behind the `skynet-gis` Cargo feature. Default JCODE builds are unaffected.
2. **Configurable**. Prefer TOML config over hard-coded behavior.
3. **Pluggable**. New capabilities should be modules, not core changes.
4. **Fast**. Use parallelism (`tokio`, `rayon`, `walkdir`) for tree-scale work.
5. **Tested**. Unit tests should not require a Chromium tree. Integration tests may skip gracefully when real source trees are absent.

## Adding a new GIS module

1. Create `src/modules/your_module.rs`.
2. Implement the `GisModule` trait:

```rust
use anyhow::Result;
use crate::modules::{GisModule, ModuleContext, ModuleOutput};

pub struct YourModule;

impl GisModule for YourModule {
    fn name(&self) -> &str {
        "your_module"
    }

    fn run(&self, target: &str, ctx: &ModuleContext) -> Result<ModuleOutput> {
        Ok(ModuleOutput {
            module: self.name().to_string(),
            target: target.to_string(),
            artifacts: vec![format!("artifact-for-{}", target)],
            summary: format!("Ran {} on {}", self.name(), target),
        })
    }
}
```

3. Register it in `src/modules/mod.rs`:

```rust
pub mod your_module;
// ...
registry.register(Box::new(your_module::YourModule));
```

4. Add a test in `src/modules/mod.rs` or in your new file.

## Adding a native JCODE tool

If the module needs to be callable by the model:

1. Create `crates/jcode-app-core/src/tool/skynet_your_tool.rs`.
2. Implement the `Tool` trait (see `skynet_scan.rs` for a template).
3. Register it behind `#[cfg(feature = "skynet-gis")]` in `crates/jcode-app-core/src/tool/mod.rs`.

## Adding an MCP tool

If the same capability should be exposed via the standalone MCP server, update `src/bin/mcp_server.rs`:

1. Add a `ToolDef` to `tools()`.
2. Add a handler arm in `handle_tools_call()`.

## Before submitting

- `cargo fmt -p jcode-skynet-gis`
- `cargo clippy -p jcode-skynet-gis --all-targets -- -D warnings`
- `cargo test -p jcode-skynet-gis --all-targets`
- `cargo check --bin jcode --features skynet-gis`

## Opening a PR

Use the helper script from the repo root:

```bash
GITHUB_USER=yourname scripts/push-upstream-pr.sh
```

If you are adding a new module, include:
- What target workflow it serves
- A minimal config snippet
- Test output or a manual run transcript
