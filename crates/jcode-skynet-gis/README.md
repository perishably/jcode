# jcode-skynet-gis

Optional, feature-gated "General Intelligence Swarm" / Empire hunting hub for JCODE.

This crate provides native Rust replacements for the Python `skynet_*` helper scripts used in Empire workflows. It is designed to be fast, configurable, and upstream-friendly.

## Features

- **Parallel source-intelligence scanning** over huge trees (Chromium-scale)
- **Directed fuzzer seed generation** for Chrome VRP targets
- **Crash preservation** that archives dumps/logs from ephemeral VMs
- **Pluggable modules** (`hunt_coordinator`, `build_target`, and easy to extend)
- **MCP server** exposing GIS tools via stdio JSON-RPC

## Building

The crate is built when the `skynet-gis` feature is enabled on the JCODE workspace:

```bash
cargo build --release --features skynet-gis
```

Default builds omit this crate entirely.

## Configuration

Create `~/.jcode/config/skynet-gis.toml`:

```toml
source_roots = ["L:\\chromium\\src"]
parallelism = 8
seed_generation = true

[empire]
primary_targets = ["mojo", "gpu", "sandbox", "indexeddb", "fsa"]
preserve_crashes = true

[empire.preservation]
archive_dir = "L:\\skynet-crash-archive"
scan_dirs = ["L:\\fuzz-out", "L:\\vm-dumps"]
```

## Native tools

When enabled, JCODE registers:

- `skynet_scan_source` — scan configured source roots for files relevant to a target
- `skynet_generate_seeds` — generate fuzzer seeds for a target
- `skynet_preserve_crashes` — copy crash artifacts to a safe archive

## MCP server

The standalone MCP server can be wired into `~/.jcode/config/mcp.json`:

```json
{
  "servers": {
    "skynet-gis": {
      "command": "jcode-skynet-gis-mcp-server.exe"
    }
  }
}
```

It exposes the same three tools over stdio JSON-RPC.

## Adding a new module

1. Add a Rust file under `src/modules/`
2. Implement the `GisModule` trait
3. Register it in `src/modules/mod.rs`
4. Optionally add a tool wrapper in `crates/jcode-app-core/src/tool/skynet_*.rs`

See `src/modules/hunt_coordinator.rs` for an example.

## Testing

```bash
cargo test -p jcode-skynet-gis
```

Integration tests skip automatically if the local Chromium tree is not present.
