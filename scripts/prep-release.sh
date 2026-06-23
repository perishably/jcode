#!/usr/bin/env bash
# Generate a draft release-notes markdown file for the current skynet-gis branch.
#
# Usage:
#   scripts/prep-release.sh [tag]
#
# Output is written to .github/skynet-gis-release-notes.md

set -euo pipefail

TAG="${1:-v0.1.0-skynet-gis}"
OUT=".github/skynet-gis-release-notes.md"

mkdir -p .github

cat > "$OUT" <<'EOF'
# Skynet GIS ${TAG}

## Highlights

- Native Rust GIS Hub crate (`jcode-skynet-gis`) integrated behind the optional `skynet-gis` Cargo feature.
- Parallel source-intelligence scanner over huge source trees.
- Directed fuzzer seed generation for Chrome VRP targets.
- Crash preservation for ephemeral VM / Hyper-V workflows.
- Pluggable modules: `hunt_coordinator`, `build_target`.
- Standalone stdio MCP server exposing GIS tools.

## New tools

| Tool | Purpose |
|------|---------|
| `skynet_scan_source` | Scan configured source roots for target-relevant files |
| `skynet_generate_seeds` | Generate directed fuzzer seeds |
| `skynet_preserve_crashes` | Archive crashes and adjacent logs |
| `skynet_status` | Report hub config and available modules |
| `skynet_run_module` | Execute a named GIS module |

## Bug fixes

- Fixed `Instant - Duration` overflow panic in TUI cache helpers on Windows.

## Migration from Python scripts

| Old Python helper | New Rust equivalent |
|-------------------|---------------------|
| `skynet_scan.py` | `skynet_scan_source` tool + `jcode-skynet-gis` scanner |
| `skynet_seed_gen.py` | `skynet_generate_seeds` tool + `seeds::SeedEngine` |
| `skynet_crash_archive.py` | `skynet_preserve_crashes` tool + `crash_preservation` |

## Configuration

See `crates/jcode-skynet-gis/README.md` for a sample TOML config.

## Install

```bash
cargo build --release --features skynet-gis --bin jcode
cargo build --release -p jcode-skynet-gis --bin jcode-skynet-gis-mcp-server
```
EOF

# Replace the literal ${TAG} placeholder with the actual tag.
sed -i.bak "s/\${TAG}/${TAG}/g" "$OUT"
rm -f "${OUT}.bak"

echo "Draft release notes written to ${OUT}"
