# Push the current Empire/Skynet GIS branch to your GitHub fork and open PRs.
# Run from PowerShell in the repo root:
#   $env:GITHUB_USER = "yourgithubname"
#   .\scripts\push-upstream-pr.ps1

$ErrorActionPreference = "Stop"

$Upstream = "1jehuang/jcode"
$Branch = git branch --show-current
$GitHubUser = $env:GITHUB_USER

if (-not $GitHubUser) {
    Write-Host "Set your GitHub username first:" -ForegroundColor Red
    Write-Host '  $env:GITHUB_USER = "yourgithubname"' -ForegroundColor Yellow
    exit 1
}

$Fork = "$GitHubUser/jcode"
$OriginUrl = "https://github.com/$Fork.git"

# Check gh CLI.
if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
    Write-Host "GitHub CLI (gh) not found. Install from https://cli.github.com/" -ForegroundColor Red
    exit 1
}

# Check gh auth.
$authOk = $false
try {
    $null = gh auth token 2>&1
    $authOk = ($LASTEXITCODE -eq 0)
} catch {}
if (-not $authOk) {
    Write-Host "Run 'gh auth login' first." -ForegroundColor Red
    exit 1
}

# Ensure fork exists.
$forkExists = $false
try {
    $null = gh repo view $Fork 2>&1
    $forkExists = ($LASTEXITCODE -eq 0)
} catch {}
if (-not $forkExists) {
    Write-Host "Creating fork $Fork..." -ForegroundColor Cyan
    gh repo fork $Upstream --clone=false
    Start-Sleep -Seconds 2
} else {
    Write-Host "Fork $Fork already exists." -ForegroundColor Green
}

# Add remote if missing.
$remotes = git remote
if ($remotes -notcontains $GitHubUser) {
    git remote add $GitHubUser $OriginUrl
    Write-Host "Added remote $GitHubUser -> $OriginUrl" -ForegroundColor Green
} else {
    Write-Host "Remote $GitHubUser already present." -ForegroundColor Green
}

# Push branch.
Write-Host "Pushing $Branch to $GitHubUser..." -ForegroundColor Cyan
git push -u $GitHubUser $Branch

# Helper to open a PR if it doesn't already exist.
function Open-Pr($Title, $Body) {
    $existing = $false
    try {
        $prs = gh pr list --repo $Upstream --author $GitHubUser --json title 2>&1 | ConvertFrom-Json
        $existing = $prs | Where-Object { $_.title -eq $Title }
    } catch {}
    if ($existing) {
        Write-Host "PR already exists: $Title" -ForegroundColor Yellow
        return
    }
    Write-Host "Opening PR: $Title" -ForegroundColor Cyan
    $temp = New-TemporaryFile
    $Body | Out-File -FilePath $temp -Encoding utf8
    gh pr create --repo $Upstream --base master --head "$GitHubUser`:$Branch" --title "$Title" --body-file $temp
    Remove-Item $temp
}

$overflowBody = @'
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
'@

$skynetBody = @'
## Summary
Adds an optional `skynet-gis` feature and a new `jcode-skynet-gis` crate that ports/augments the Empire Python `skynet_*` scripts into native Rust.

## What's included
- `crates/jcode-skynet-gis/`: high-performance GIS hub with configurable TOML
  - Parallel source-intelligence scanner (`skynet_scan_source`)
  - Directed fuzzer seed generation (`skynet_generate_seeds`) with `chrome_vrp` and `fuzz_director` modules
  - Crash preservation (`skynet_preserve_crashes`) for ephemeral VM workflows
  - Pluggable modules: `hunt_coordinator`, `build_target`
  - Standalone stdio MCP server (`jcode-skynet-gis-mcp-server`)
- `crates/jcode-app-core/src/tool/skynet_*.rs`: native tool wrappers
- Feature flag plumbing: root -> `jcode-tui` -> `jcode-app-core`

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
'@

Open-Pr "fix(tui): avoid Instant - Duration overflow on Windows cache backdating" $overflowBody
Open-Pr "feat(skynet-gis): add customizable GIS Hub crate, tools, MCP server, and modules" $skynetBody

Write-Host "Done. Visit https://github.com/$Upstream/pulls to review your PRs." -ForegroundColor Green
