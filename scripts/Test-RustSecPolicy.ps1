[CmdletBinding()]
param([Parameter(Mandatory)][string]$ScratchRoot)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# These fixtures exercise report handling. They never invoke real Cargo, Git or RustSec processes.
$root = Join-Path ([IO.Path]::GetFullPath($ScratchRoot)) ("rustsec-policy-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path (Join-Path $root 'docs/evidence/gate0') | Out-Null
$policy = @{
    schema = 'forge.rustsec-policy'
    schema_version = 1
    allowed_warnings = @(@{
        id = 'RUSTSEC-2000-0004'
        kind = 'unsound'
        package = 'local-patch'
        version = '0.1.0'
        distribution_blocking = $true
    })
}
$policy | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $root 'docs/evidence/gate0/RUSTSEC_POLICY.json')
$lockText = @'
version = 4

[[package]]
name = "fixture"
version = "1.2.3"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "local-patch"
version = "0.1.0"
'@
$lockText | Set-Content -LiteralPath (Join-Path $root 'Cargo.lock')

$fixture = @{ scenario = 'clean'; database_reads = 0 }
Set-Item Function:\cargo -Value ({
    $global:LASTEXITCODE = 0
    if ('--version' -in $args) {
        if ($fixture.scenario -eq 'tool-unavailable') {
            $global:LASTEXITCODE = 101
            Write-Error 'no such command: audit' -ErrorAction Continue
            return
        }
        return 'cargo-audit fixture'
    }
    if ($args[0] -eq 'tree') {
        if ($fixture.scenario -eq 'tree-error') { $global:LASTEXITCODE = 101; return }
        'test-project v0.1.0'
        if ($fixture.scenario -eq 'selected') { 'fixture v1.2.3 (*)' }
        return
    }
    if ($args[0] -eq 'deny' -and $fixture.scenario -eq 'deny-index-incomplete') {
        Write-Error 'warning[index-cache-load-failure]: fixture registry entry unavailable' -ErrorAction Continue
        return
    }
    if ($args[0] -ne 'audit' -or '--file' -notin $args) { throw 'Expected an explicit lockfile audit.' }
    if ($fixture.scenario -eq 'offline') { $global:LASTEXITCODE = 101; return }
    if ($fixture.scenario -in @('database-stale', 'database-unavailable', 'tool-unavailable')) {
        throw 'Preflight should have skipped the audit.'
    }
    if ($fixture.scenario -eq 'lock-unreadable') {
        $global:LASTEXITCODE = 1
        Write-Error "couldn't load fixture/Cargo.lock: failed to parse lockfile" -ErrorAction Continue
        return
    }
    if ($fixture.scenario -eq 'registry-incomplete') {
        Write-Error "couldn't check if the package is yanked: fixture registry entry unavailable" -ErrorAction Continue
    }

    $package = @{ name = 'fixture'; version = '1.2.3' }
    $report = @{
        settings = @{
            ignore = @()
            target_arch = @()
            target_os = @()
            severity = $null
            informational_warnings = @('unmaintained', 'unsound', 'notice')
        }
        vulnerabilities = @{ found = $false; count = 0; list = @() }
        warnings = @{}
    }
    switch ($fixture.scenario) {
        'yanked' { $report.warnings.yanked = @(@{ advisory = $null; kind = 'yanked'; package = $package }) }
        'vulnerability' {
            $global:LASTEXITCODE = 1
            $report.vulnerabilities = @{ found = $true; count = 1; list = @(@{ advisory = @{ id = 'RUSTSEC-2000-0001' }; package = $package }) }
        }
        { $_ -in @('selected', 'unselected', 'tree-error') } {
            $report.warnings.unmaintained = @(@{ advisory = @{ id = 'RUSTSEC-2000-0002' }; kind = 'unmaintained'; package = $package })
        }
    }
    $report | ConvertTo-Json -Depth 8 -Compress
}).GetNewClosure()

function git {
    $global:LASTEXITCODE = 0
    $fixture.database_reads++
    if ($fixture.scenario -eq 'database-unavailable') { $global:LASTEXITCODE = 128; return }
    $revision = if ($fixture.scenario -eq 'database-changed' -and $fixture.database_reads -eq 2) {
        '0000000000000000000000000000000000000002'
    } else {
        '0000000000000000000000000000000000000001'
    }
    $date = [DateTimeOffset]::UtcNow
    if ($fixture.scenario -eq 'database-stale') { $date = $date.AddDays(-91) }
    "$revision|$($date.ToString('yyyy-MM-ddTHH:mm:sszzz'))"
}

function Test-Scenario {
    param([string]$Scenario, [string]$ExpectedFailure, [string]$ExpectedStatus, [switch]$WithCargoDeny)

    $fixture.scenario = $Scenario
    $fixture.database_reads = 0
    $path = Join-Path $root $Scenario
    $failure = ''
    try {
        & (Join-Path $PSScriptRoot 'Test-RustSec.ps1') -RepositoryRoot $root -NoFetch -ReceiptDirectory $path -WithCargoDeny:$WithCargoDeny 3>$null | Out-Null
    } catch {
        $failure = $_.Exception.Message
    }
    if ($ExpectedFailure) {
        if (-not $failure.Contains($ExpectedFailure)) { throw "Wrong result for $Scenario. $failure" }
    } elseif ($failure) {
        throw "Unexpected failure for $Scenario. $failure"
    }
    $receipt = Get-Content -Raw -LiteralPath (Join-Path $path 'receipt.json') | ConvertFrom-Json
    if ($ExpectedStatus -and $receipt.results[0].rustsec_status -ne $ExpectedStatus) {
        throw "Wrong receipt status for $Scenario. $($receipt.results[0].rustsec_status)"
    }
    $receipt.results[0]
}

$clean = Test-Scenario 'clean' -ExpectedStatus 'report_valid'
if ($clean.distribution_blockers -notcontains 'RUSTSEC-2000-0004|unsound|local-patch|0.1.0') {
    throw 'The local backport no longer carries its distribution blocker in the receipt.'
}
Test-Scenario 'yanked' 'unexpected warning -|yanked|fixture|1.2.3' | Out-Null
Test-Scenario 'vulnerability' 'vulnerability RUSTSEC-2000-0001|fixture|1.2.3' | Out-Null
Test-Scenario 'offline' 'cargo-audit produced no JSON' 'scan_error' | Out-Null
Test-Scenario 'selected' 'unexpected warning RUSTSEC-2000-0002|unmaintained|fixture|1.2.3' | Out-Null
Test-Scenario 'tree-error' 'Cargo could not verify the selected packages' | Out-Null
$unselected = Test-Scenario 'unselected'
if ($unselected.unselected_maintenance_warnings -notcontains 'RUSTSEC-2000-0002|unmaintained|fixture|1.2.3') {
    throw 'An unselected maintenance warning was lost from the receipt.'
}
Test-Scenario 'tool-unavailable' 'cargo-audit is unavailable' 'tool_unavailable' | Out-Null
Test-Scenario 'database-unavailable' 'Could not read the cached RustSec database revision' 'database_unavailable' | Out-Null
Test-Scenario 'database-stale' 'older than 90 days' 'database_stale' | Out-Null
Test-Scenario 'database-changed' 'database changed during validation' 'database_changed' | Out-Null
Test-Scenario 'lock-unreadable' 'failed to parse lockfile' 'lock_unreadable' | Out-Null
Test-Scenario 'registry-incomplete' 'could not check all yanked versions' 'registry_incomplete' | Out-Null
$diagnosticLog = Get-Content -Raw -LiteralPath (Join-Path $root 'registry-incomplete/workspace-rustsec.log')
if ($diagnosticLog -notmatch 'fixture registry entry unavailable') {
    throw 'The audit diagnostic was lost from the receipt directory.'
}
@('[advisories]', 'yanked = "deny"') | Set-Content -LiteralPath (Join-Path $root 'deny.toml')
Test-Scenario 'deny-index-incomplete' 'cargo-deny could not check all yanked versions' 'report_valid' -WithCargoDeny | Out-Null
Move-Item -LiteralPath (Join-Path $root 'Cargo.lock') -Destination (Join-Path $root 'saved-Cargo.lock')
Test-Scenario 'missing' 'Missing lockfile' 'lock_missing' | Out-Null
if (Test-Path -LiteralPath (Join-Path $root 'Cargo.lock')) { throw 'The audit generated a missing lockfile.' }

Write-Output 'FORGE_RUSTSEC_FIXTURES_PASS scenarios=15'
