[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateSet("build", "serve")]
    [string]$Action,
    [string]$Dist
)

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

$repositoryRoot = Split-Path -Parent $PSScriptRoot
$studioRoot = Join-Path $repositoryRoot "apps/forge_studio"
$keys = @('NO_COLOR', 'CARGO_HOME', 'CARGO_TARGET_DIR', 'CARGO_INCREMENTAL', 'TEMP', 'TMP')
$previous = @{}
foreach ($key in $keys) {
    $previous[$key] = [Environment]::GetEnvironmentVariable($key, 'Process')
}
$buildRoot = Join-Path $repositoryRoot '.build'

try {
    # Trunk accepts only boolean strings for NO_COLOR. Normalize inherited
    # values such as the commonly used "1" so Tauri hooks stay reproducible.
    $env:NO_COLOR = "true"
    if (-not $env:CARGO_HOME) { $env:CARGO_HOME = Join-Path $buildRoot 'cargo-home' }
    if (-not $env:CARGO_TARGET_DIR) {
        $env:CARGO_TARGET_DIR = Join-Path $buildRoot 'cargo-target'
        $env:TEMP = Join-Path $buildRoot 'tmp'
        $env:TMP = $env:TEMP
        $null = New-Item -ItemType Directory -Force -Path $env:TEMP
    }
    if (-not $env:CARGO_INCREMENTAL) { $env:CARGO_INCREMENTAL = '0' }
    $distOptions = @()
    if ($Dist) { $distOptions = @('--dist', [IO.Path]::GetFullPath($Dist, (Get-Location).ProviderPath)) }
    Push-Location $studioRoot
    try {
        if ($Action -eq "build") {
            & trunk build --release --config Trunk.toml @distOptions
        } else {
            & trunk serve --config Trunk.toml
        }

        if ($LASTEXITCODE -ne 0) {
            throw "trunk $Action failed with exit code $LASTEXITCODE."
        }
    } finally {
        Pop-Location
    }
} finally {
    foreach ($key in $keys) {
        [Environment]::SetEnvironmentVariable($key, $previous[$key], 'Process')
    }
}
