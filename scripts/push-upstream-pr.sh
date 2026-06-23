#!/usr/bin/env bash
# Push the current Empire/Skynet GIS branch to your GitHub fork and open PRs.
#
# Usage (run from repo root):
#   GITHUB_USER=yourname scripts/push-upstream-pr.sh
#
# The script will:
#   1. Prompt for a GitHub personal access token if GH_TOKEN is not set.
#   2. Create a fork of 1jehuang/jcode under your user if it does not exist.
#   3. Add your fork as a remote named <yourname>.
#   4. Push the current branch to your fork.
#   5. Open two focused PRs:
#        - "fix(tui): avoid Instant - Duration overflow on Windows cache backdating"
#        - "feat(skynet-gis): add customizable GIS Hub crate, tools, MCP server, and modules"

set -euo pipefail

UPSTREAM="1jehuang/jcode"
BRANCH="${1:-$(git branch --show-current)}"
GITHUB_USER="${GITHUB_USER:-}"

if [[ -z "$GITHUB_USER" ]]; then
    echo "Set GITHUB_USER to your GitHub username, e.g.:"
    echo "  GITHUB_USER=yourname scripts/push-upstream-pr.sh"
    exit 1
fi

if ! command -v gh >/dev/null 2>&1; then
    echo "The GitHub CLI (gh) is required. Install from https://cli.github.com/"
    exit 1
fi

if ! gh auth status >/dev/null 2>&1; then
    echo "Please authenticate gh first: gh auth login"
    exit 1
fi

FORK="${GITHUB_USER}/jcode"
ORIGIN_URL="https://github.com/${FORK}.git"

# Ensure the fork exists.
if ! gh repo view "$FORK" >/dev/null 2>&1; then
    echo "Creating fork ${FORK}..."
    gh repo fork "$UPSTREAM" --clone=false
    sleep 2
else
    echo "Fork ${FORK} already exists."
fi

# Add fork remote if missing.
if ! git remote | grep -qx "${GITHUB_USER}"; then
    git remote add "${GITHUB_USER}" "$ORIGIN_URL"
    echo "Added remote ${GITHUB_USER} -> ${ORIGIN_URL}"
else
    echo "Remote ${GITHUB_USER} already present."
fi

# Push branch.
echo "Pushing branch ${BRANCH} to ${GITHUB_USER}..."
git push -u "${GITHUB_USER}" "${BRANCH}"

# Open focused PRs if they do not already exist.
PR_BASE="${2:-master}"

open_pr() {
    local title="$1"
    local body="$2"
    local head="${GITHUB_USER}:${BRANCH}"
    local existing
    existing=$(gh pr list --repo "$UPSTREAM" --head "$BRANCH" --json title --jq '.[] | select(.title == "'"$title"'") | .title')
    if [[ -n "$existing" ]]; then
        echo "PR already exists: ${title}"
        return
    fi
    echo "Opening PR: ${title}"
    gh pr create \
        --repo "$UPSTREAM" \
        --base "$PR_BASE" \
        --head "$head" \
        --title "$title" \
        --body "$body"
}

OVERFLOW_BODY=$(cat <<'EOF'
## Problem
On Windows (and other platforms where the monotonic clock starts near zero), backdating an `Instant` by subtracting a `Duration` can panic when the clock has not yet advanced far enough:

```rust
let t = Instant::now() - Duration::from_secs(...);
```

This was observed in `jcode-tui` cache helpers where stale cache timestamps are computed by subtracting a TTL from the current instant.

## Fix
Replace raw `Instant - Duration` with a `checked_sub` helper that falls back to `Instant::now()` when the subtraction would overflow:

```rust
fn stale_instant(backdate: Duration) -> Instant {
    Instant::now()
        .checked_sub(backdate)
        .unwrap_or_else(Instant::now)
}
```

All call sites in `crates/jcode-tui/src/tui/app/helpers.rs` are updated.

## Testing
- Added a regression test in `crates/jcode-tui/src/tui/app/helpers.rs`.
- Local build passes on Windows with `cargo build -p jcode-tui`.

## Related
Fixes a real-world panic during startup on Windows-heavy installs.
EOF
)

SKYNET_BODY=$(cat <<'EOF'
## Summary
Adds an optional `skynet-gis` feature and a new `jcode-skynet-gis` crate that ports/augments the Empire Python `skynet_*` scripts into native Rust.

## What's included
- `crates/jcode-skynet-gis/`: high-performance GIS hub with configurable TOML
  - Parallel source-intelligence scanner (`skynet_scan_source`)
  - Directed seed generation (`skynet_generate_seeds`) with `chrome_vrp` and `fuzz_director` modules
  - Crash preservation (`skynet_preserve_crashes`) for ephemeral VM workflows
  - Pluggable modules: `hunt_coordinator`, `build_target`
  - Standalone stdio MCP server (`jcode-skynet-gis-mcp-server`)
- `crates/jcode-app-core/src/tool/skynet_*.rs`: native tool wrappers
- Feature flag plumbing: root → `jcode-tui` → `jcode-app-core`

## Usage
1. Build with the feature enabled: `cargo build --release --features skynet-gis`
2. Copy the example config to `~/.jcode/config/skynet-gis.toml` and tune `source_roots` and `empire.primary_targets`.
3. Run `jcode` and invoke `skynet_scan_source`, `skynet_generate_seeds`, or `skynet_preserve_crashes`.

## Backwards compatibility
Everything is behind the optional `skynet-gis` Cargo feature. Default builds are unchanged.

## Testing
- Unit tests in `crates/jcode-skynet-gis/src/lib.rs` (config roundtrip, filename/content hits).
- Real-world integration test against `L:\chromium\src\mojo` and `L:\chromium\src\gpu`.
- MCP server tested via manual stdio JSON-RPC exchange.
EOF
)

open_pr "fix(tui): avoid Instant - Duration overflow on Windows cache backdating" "$OVERFLOW_BODY"
open_pr "feat(skynet-gis): add customizable GIS Hub crate, tools, MCP server, and modules" "$SKYNET_BODY"

echo "Done. Visit https://github.com/${UPSTREAM}/pulls to review your PRs."
