[CmdletBinding()]
param(
    [string]$RepositoryRoot = (Split-Path -Parent $PSScriptRoot),
    [ValidateSet("all", "workspace", "launcher", "delivery", "navigation", "gpu")]
    [string]$Scope = "workspace",
    [switch]$NoFetch,
    [switch]$WithCargoDeny,
    [string]$DatabasePath,
    [string]$ReceiptDirectory
)

$ErrorActionPreference = "Stop"
$PSNativeCommandUseErrorActionPreference = $false
Set-StrictMode -Version Latest

function Get-WarningKey {
    param([Parameter(Mandatory)] $Warning)
    return "$($Warning.id)|$($Warning.kind)|$($Warning.package)|$($Warning.version)"
}

function Get-LockPackageSource {
    param([string]$LockText, [string]$Name, [string]$Version)

    # Cargo writes name, version and optional source consecutively in each package header.
    $pattern = '(?m)^\[\[package\]\]\r?\nname = "' + [regex]::Escape($Name) +
        '"\r?\nversion = "' + [regex]::Escape($Version) + '"\r?\n(?:source = "(?<source>[^"\r\n]+)")?'
    foreach ($match in [regex]::Matches($LockText, $pattern)) {
        $match.Groups['source'].Value
    }
}

function Get-RustSecDatabaseSnapshot {
    param([string]$Path)

    $snapshot = (& git --git-dir (Join-Path $Path ".git") log -1 "--format=%H|%cI" HEAD 2>$null | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $snapshot -notmatch '^(?<revision>[0-9a-f]{40,64})\|(?<date>.+)$') {
        return $null
    }
    $date = [DateTimeOffset]::MinValue
    if (-not [DateTimeOffset]::TryParseExact($Matches.date, 'yyyy-MM-ddTHH:mm:sszzz',
            [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::None, [ref]$date)) {
        return $null
    }
    [pscustomobject]@{ revision = $Matches.revision; commit_date = $date }
}

$root = [IO.Path]::GetFullPath($RepositoryRoot)
$policyPath = Join-Path $root "docs/evidence/gate0/RUSTSEC_POLICY.json"
$denyConfig = Join-Path $root "deny.toml"
$policy = Get-Content -LiteralPath $policyPath -Raw | ConvertFrom-Json
if ($policy.schema -ne "forge.rustsec-policy" -or $policy.schema_version -ne 1) {
    throw "Unsupported RustSec policy schema in $policyPath."
}

$manifests = [ordered]@{
    workspace = "Cargo.toml"
    launcher = "apps/forge_launcher/Cargo.toml"
    delivery = "tools/forge_delivery/Cargo.toml"
    navigation = "tools/forge_navigation_benchmark/Cargo.toml"
    gpu = "tools/forge_gpu_kernel_check/Cargo.toml"
}
$subjects = if ($Scope -eq "all") { @($manifests.Keys) } else { @($Scope) }
if (-not $DatabasePath) {
    $cargoHome = $env:CARGO_HOME
    if (-not $cargoHome) {
        $cargoHome = Join-Path ([Environment]::GetFolderPath("UserProfile")) ".cargo"
    }
    $DatabasePath = Join-Path $cargoHome "advisory-db"
}
$DatabasePath = [IO.Path]::GetFullPath($DatabasePath)
if ($ReceiptDirectory) {
    $ReceiptDirectory = [IO.Path]::GetFullPath($ReceiptDirectory)
    New-Item -ItemType Directory -Force -Path $ReceiptDirectory | Out-Null
}

$results = @()
$toolErrors = @()
$auditNoFetch = $NoFetch.IsPresent
$auditRevision = $null
# Use the default upstream expiration for the cache that --no-fetch opens directly.
$advisoryMaxAge = [TimeSpan]::FromDays(90)
Push-Location $root
try {
    $auditVersion = (& cargo audit --version 2>&1 | Out-String).Trim()
    $auditAvailable = $LASTEXITCODE -eq 0
    if (-not $auditAvailable) {
        $toolErrors += "cargo-audit is unavailable. See scripts/Bootstrap-Rust.ps1. $auditVersion"
        $auditVersion = $null
    }
    $denyVersion = $null
    if ($WithCargoDeny) {
        $denyVersion = (& cargo deny --version | Out-String).Trim()
        if ($LASTEXITCODE -ne 0) {
            $toolErrors += "cargo-deny is unavailable. See scripts/Bootstrap-Rust.ps1."
        } elseif (-not $NoFetch) {
            & cargo deny --manifest-path (Join-Path $root "Cargo.toml") --config $denyConfig fetch db
            if ($LASTEXITCODE -ne 0) { $toolErrors += "cargo-deny could not refresh its advisory database." }
        }
    }

    foreach ($subject in $subjects) {
        $manifest = $manifests[$subject]
        $lockPath = Join-Path (Split-Path -Parent (Join-Path $root $manifest)) "Cargo.lock"
        $result = [ordered]@{
            scope = $subject
            manifest = $manifest
            lock_sha256 = $null
            rustsec_exit = $null
            rustsec_status = "not_run"
            rustsec_revision = $null
            rustsec_commit_utc = $null
            cargo_deny_exit = $null
            vulnerabilities = @()
            unexpected_warnings = @()
            missing_warnings = @()
            unselected_maintenance_warnings = @()
            distribution_blockers = @()
            errors = @()
        }
        if (-not (Test-Path -LiteralPath $lockPath -PathType Leaf)) {
            $result.rustsec_status = "lock_missing"
            $result.errors += "Missing lockfile $lockPath."
            $results += [pscustomobject]$result
            continue
        }
        try {
            $result.lock_sha256 = (Get-FileHash -LiteralPath $lockPath).Hash.ToLowerInvariant()
            $lockText = Get-Content -LiteralPath $lockPath -Raw
        } catch {
            $result.rustsec_status = "lock_unreadable"
            $result.errors += "Could not read lockfile $lockPath. $($_.Exception.Message)"
            $results += [pscustomobject]$result
            continue
        }
        if ($WithCargoDeny -and -not $NoFetch) {
            & cargo fetch --locked --manifest-path $manifest
            if ($LASTEXITCODE -ne 0) {
                $result.errors += "Cargo could not fetch the locked packages (exit $LASTEXITCODE)."
            }
        }
        try {
            if (-not $auditAvailable) {
                $result.rustsec_status = "tool_unavailable"
                throw "cargo-audit is unavailable."
            }
            $before = $null
            if ($auditNoFetch) {
                $before = Get-RustSecDatabaseSnapshot -Path $DatabasePath
                if (-not $before) {
                    $result.rustsec_status = "database_unavailable"
                    throw "Could not read the cached RustSec database revision at $DatabasePath."
                }
                $result.rustsec_revision = $before.revision
                $result.rustsec_commit_utc = $before.commit_date.UtcDateTime.ToString("o")
                if (([DateTimeOffset]::UtcNow - $before.commit_date) -gt $advisoryMaxAge) {
                    $result.rustsec_status = "database_stale"
                    throw "The cached RustSec database is older than $($advisoryMaxAge.Days) days. Refresh the advisory database and retry."
                }
            }
            $auditArguments = @("audit", "--color", "never", "--db", $DatabasePath, "--file", $lockPath, "--json")
            if ($auditNoFetch) { $auditArguments += "--no-fetch" }
            $output = @(& cargo @auditArguments 2>&1)
            $result.rustsec_exit = $LASTEXITCODE
            $auditRaw = ($output | Where-Object { $_ -isnot [Management.Automation.ErrorRecord] } | Out-String)
            $diagnostics = ($output | Where-Object { $_ -is [Management.Automation.ErrorRecord] } | Out-String).Trim()
            if ($ReceiptDirectory) {
                $auditRaw | Set-Content -Encoding utf8 -LiteralPath (Join-Path $ReceiptDirectory "$subject-rustsec.json")
                $diagnostics | Set-Content -Encoding utf8 -LiteralPath (Join-Path $ReceiptDirectory "$subject-rustsec.log")
            }
            $result.rustsec_status = "report_invalid"
            if (-not $auditRaw.Trim()) {
                $result.rustsec_status = "scan_error"
                if ($diagnostics -match "(?i)couldn.t (?:fetch|load) advisory database|error loading advisory database") {
                    $result.rustsec_status = "database_unavailable"
                } elseif ($diagnostics -match "(?i)couldn.t load .*Cargo\.lock") {
                    $result.rustsec_status = "lock_unreadable"
                }
                throw "cargo-audit produced no JSON (exit $($result.rustsec_exit)). $diagnostics"
            }
            $audit = $auditRaw | ConvertFrom-Json
            if ($audit.settings.ignore.Count -or $audit.settings.target_arch.Count -or $audit.settings.target_os.Count -or
                $audit.settings.severity -or @("unmaintained", "unsound", "notice" | Where-Object { $_ -notin $audit.settings.informational_warnings }).Count) {
                throw "cargo-audit applied filters that change the advisory coverage."
            }
            $after = Get-RustSecDatabaseSnapshot -Path $DatabasePath
            if (-not $after) {
                $result.rustsec_status = "database_unavailable"
                throw "The RustSec database revision could not be verified."
            }
            $result.rustsec_revision = $after.revision
            $result.rustsec_commit_utc = $after.commit_date.UtcDateTime.ToString("o")
            if (($before -and $after.revision -ne $before.revision) -or
                ($auditRevision -and $after.revision -ne $auditRevision)) {
                $result.rustsec_status = "database_changed"
                throw "The RustSec database changed during validation."
            }
            if (([DateTimeOffset]::UtcNow - $after.commit_date) -gt $advisoryMaxAge) {
                $result.rustsec_status = "database_stale"
                throw "The RustSec database is older than $($advisoryMaxAge.Days) days. Refresh the advisory database and retry."
            }
            $auditRevision = $after.revision
            $auditNoFetch = $true

            $result.vulnerabilities = @($audit.vulnerabilities.list | ForEach-Object {
                "$($_.advisory.id)|$($_.package.name)|$($_.package.version)"
            })
            if ($audit.vulnerabilities.count -ne $result.vulnerabilities.Count -or
                [bool]$audit.vulnerabilities.found -ne ($result.vulnerabilities.Count -gt 0)) {
                throw "cargo-audit returned inconsistent vulnerability counts."
            }
            if ($result.rustsec_exit -ne 0 -and -not $result.vulnerabilities.Count) {
                throw "cargo-audit failed (exit $($result.rustsec_exit))."
            }
            $actualKeys = @(foreach ($group in $audit.warnings.PSObject.Properties) {
                foreach ($warning in @($group.Value)) {
                    Get-WarningKey @{
                        id = if ($warning.advisory) { $warning.advisory.id } else { "-" }
                        kind = $warning.kind
                        package = $warning.package.name
                        version = $warning.package.version
                    }
                }
            })
            $expected = @(foreach ($entry in $policy.allowed_warnings) {
                $sources = @(Get-LockPackageSource -LockText $lockText -Name $entry.package -Version $entry.version)
                if ($sources.Count -and $entry.distribution_blocking) {
                    $result.distribution_blockers += Get-WarningKey $entry
                }
                # cargo-audit omits patched local packages. Their distribution status stays visible above.
                if (@($sources | Where-Object { $_ -like "registry+*" -or $_ -like "sparse+*" }).Count) {
                    Get-WarningKey $entry
                }
            })
            $result.unexpected_warnings = @($actualKeys | Where-Object { $_ -notin $expected } | Sort-Object -Unique)
            $result.missing_warnings = @($expected | Where-Object { $_ -notin $actualKeys } | Sort-Object -Unique)
            $maintenance = @($result.unexpected_warnings | Where-Object { $_ -match '^[^|]+\|unmaintained\|' })
            if ($maintenance.Count) {
                # The lock also includes optional packages that the workspace never selects.
                $tree = (& cargo tree --locked --offline --manifest-path $manifest --all-features --target all `
                    --edges normal,build,dev --prefix none --format "{p}" --color never | Out-String)
                if ($LASTEXITCODE -ne 0 -or -not $tree.Trim()) {
                    throw "Cargo could not verify the selected packages for maintenance warnings."
                }
                foreach ($warningKey in $maintenance) {
                    $parts = $warningKey.Split('|')
                    $displayName = [regex]::Escape("$($parts[2]) v$($parts[3])")
                    if ($tree -notmatch "(?m)^$displayName(?:\s|$)") {
                        $result.unselected_maintenance_warnings += $warningKey
                    }
                }
                $result.unexpected_warnings = @($result.unexpected_warnings | Where-Object {
                    $_ -notin $result.unselected_maintenance_warnings
                })
            }
            $result.rustsec_status = "report_valid"
            if ($diagnostics -match "(?i)couldn.t (?:(?:update|open) crates\.io index|check if the package is yanked)") {
                $result.rustsec_status = "registry_incomplete"
                $result.errors += "cargo-audit could not check all yanked versions. $diagnostics"
            }
        } catch {
            $result.errors += $_.Exception.Message
        }
        if ($WithCargoDeny) {
            $diagnostics = @(& cargo deny --offline --locked --manifest-path $manifest --config $denyConfig check licenses bans sources advisories 2>&1)
            $result.cargo_deny_exit = $LASTEXITCODE
            if (($diagnostics | Out-String) -match '\[(?:index-failure|index-cache-load-failure)\]') {
                $result.errors += "cargo-deny could not check all yanked versions. See its registry index diagnostics."
            }
            if ($ReceiptDirectory) {
                $diagnostics | Set-Content -Encoding utf8 -LiteralPath (Join-Path $ReceiptDirectory "$subject-cargo-deny.log")
            }
            if ($result.cargo_deny_exit -ne 0 -or -not $ReceiptDirectory) {
                $diagnostics | ForEach-Object { Write-Host $_ }
            }
        }
        try {
            if ((Get-FileHash -LiteralPath $lockPath).Hash.ToLowerInvariant() -ne $result.lock_sha256) {
                $result.errors += "The lockfile changed during validation."
            }
        } catch {
            $result.errors += "Could not re-read lockfile $lockPath. $($_.Exception.Message)"
        }
        $results += [pscustomobject]$result
    }
} finally {
    Pop-Location
}

if ($ReceiptDirectory) {
    [ordered]@{
        schema = "forge.rustsec-receipt.v1"
        generated_utc = [DateTime]::UtcNow.ToString("o")
        cargo_audit = $auditVersion
        cargo_deny = $denyVersion
        advisory_max_age_days = $advisoryMaxAge.Days
        policy_sha256 = (Get-FileHash -LiteralPath $policyPath).Hash.ToLowerInvariant()
        deny_config_sha256 = if ($WithCargoDeny) { (Get-FileHash -LiteralPath $denyConfig).Hash.ToLowerInvariant() }
        tool_errors = $toolErrors
        results = $results
    } | ConvertTo-Json -Depth 6 | Set-Content -Encoding utf8 -LiteralPath (Join-Path $ReceiptDirectory "receipt.json")
}

$failures = $toolErrors + @(foreach ($result in $results) {
    foreach ($blocker in $result.distribution_blockers) {
        Write-Warning "[$($result.scope)] Distribution blocker retained: $blocker"
    }
    foreach ($warning in $result.unselected_maintenance_warnings) {
        Write-Warning "[$($result.scope)] Maintenance warning for a package included only in the lockfile: $warning"
    }
    foreach ($problem in $result.errors) { "[$($result.scope)] $problem" }
    foreach ($vulnerability in $result.vulnerabilities) { "[$($result.scope)] vulnerability $vulnerability" }
    foreach ($warning in $result.unexpected_warnings) { "[$($result.scope)] unexpected warning $warning" }
    foreach ($warning in $result.missing_warnings) { "[$($result.scope)] missing policy warning $warning" }
    if ($WithCargoDeny -and $null -ne $result.cargo_deny_exit -and $result.cargo_deny_exit -ne 0) {
        "[$($result.scope)] cargo-deny failed (exit $($result.cargo_deny_exit))."
    }
})
if ($failures.Count) {
    throw ("Rust supply-chain validation failed." + [Environment]::NewLine + ($failures -join [Environment]::NewLine))
}
Write-Output "FORGE_RUSTSEC_POLICY_PASS vulnerabilities=0 scopes=$($subjects -join ',')"
