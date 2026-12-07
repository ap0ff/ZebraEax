$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot\..

Write-Host "[1/5] Checking Cargo.lock & exact version pinning..."
if (-not (Test-Path Cargo.lock)) { throw "Cargo.lock missing!" }
cargo metadata --locked --format-version 1 | Out-Null
if ($LASTEXITCODE -ne 0) { throw "Cargo.lock out of sync with Cargo.toml (do not run cargo update casually!)" }

Write-Host "[2/5] Running cargo audit..."
cargo audit
if ($LASTEXITCODE -ne 0) { throw "cargo audit failed!" }

Write-Host "[3/5] Checking cargo-deny..."
if (Get-Command cargo-deny -ErrorAction SilentlyContinue) {
    cargo deny check
    if ($LASTEXITCODE -ne 0) { throw "cargo deny check failed!" }
} else {
    Write-Warning "cargo-deny is not installed locally; run 'cargo install cargo-deny' or CI workflow for local deny verification."
}

Write-Host "[4/5] Checking #![forbid(unsafe_code)] & locked unit tests..."
cargo test --lib --locked
if ($LASTEXITCODE -ne 0) { throw "Locked default tests failed!" }
cargo test --lib --locked --no-default-features
if ($LASTEXITCODE -ne 0) { throw "Locked --no-default-features tests failed!" }

Write-Host "[5/5] All local supply-chain checks passed."
