[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('host','guest')][string]$Role,
    [Parameter(Mandatory)][string]$GameDirectory,
    [Parameter(Mandatory)][string]$CandidateIndex,
    [Parameter(Mandatory)][ValidatePattern('^[a-zA-Z0-9-]{1,64}$')][string]$Trial,
    [ipaddress]$RemoteEndpoint
)

$ErrorActionPreference = 'Stop'

function Get-OrdinaryItem([string]$Path) {
    $full = [IO.Path]::GetFullPath($Path)
    $prefix = [IO.Path]::GetPathRoot($full)
    foreach ($segment in $full.Substring($prefix.Length).Split([char[]]@('\','/'),[StringSplitOptions]::RemoveEmptyEntries)) {
        $prefix = Join-Path $prefix $segment
        $item = Get-Item -LiteralPath $prefix -Force
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) {
            throw 'Le chemin contient un lien de réanalyse.'
        }
    }
    Get-Item -LiteralPath $full -Force
}

function Read-Document([string]$Path) {
    $item = Get-OrdinaryItem $Path
    if ($item.PSIsContainer -or $item.Length -gt 4MB) { throw 'Document de qualification inattendu.' }
    Get-Content -LiteralPath $item.FullName -Raw -Encoding UTF8 | ConvertFrom-Json
}

function Get-Sha256([string]$Path) {
    $item = Get-OrdinaryItem $Path
    $hash = [Security.Cryptography.SHA256]::Create()
    try {
        $stream = [IO.File]::OpenRead($item.FullName)
        try {
            [BitConverter]::ToString($hash.ComputeHash($stream)).Replace('-', '').ToLowerInvariant()
        } finally { $stream.Dispose() }
    } finally { $hash.Dispose() }
}

$installation = Read-Document (Join-Path $GameDirectory 'installation.json')
$candidate = Read-Document $CandidateIndex
if ($installation.schema -ne 'forge.delivery.installation.v1' -or
    $candidate.schema -ne 'forge.delivery.private-game-candidate.v2' -or
    $candidate.rights -ne 'private_local_only') { throw 'Installation ou candidat privé inattendu.' }
$core = $installation.active.core
if ($core.id -notmatch '^game-[0-9a-f-]{36}$' -or $core.revision -notmatch '^[0-9a-f]{64}$' -or
    $core.revision -ne $candidate.application_manifest_sha256) { throw 'Le jeu actif diffère du candidat privé.' }
$application = Join-Path $GameDirectory "packages/$($core.id)/$($core.revision)"
$descriptorPath = Join-Path $application 'package-manifest.json'
if ((Get-Sha256 $descriptorPath) -ne $core.revision) { throw 'Le manifeste actif diffère de son empreinte.' }
$descriptor = Read-Document $descriptorPath
$executables = [ordered]@{}
foreach ($name in 'forge-module.exe','forge-game-launcher.exe') {
    $relative = "bin/$name"
    $entry = @($descriptor.files | Where-Object path -eq $relative)
    $digest = Get-Sha256 (Join-Path $application $relative)
    if ($entry.Count -ne 1 -or $digest -ne $entry[0].sha256) { throw "Empreinte installée invalide pour $name." }
    $executables[$name] = $digest
}
if ($executables['forge-game-launcher.exe'] -ne $candidate.installer_sha256) {
    throw 'Le lanceur installé diffère du candidat privé.'
}
$modules = @(foreach ($module in $candidate.modules) {
    if ($module.module_id -notmatch '^[0-9a-f-]{36}$' -or
        $module.transport_manifest_sha256 -notmatch '^[0-9a-f]{64}$') { throw 'Identité de module invalide.' }
    $pack = $installation.active.packs.PSObject.Properties[$module.module_id].Value
    if ($pack.revision -ne $module.transport_manifest_sha256) { throw 'Le module actif diffère du candidat.' }
    $path = Join-Path $GameDirectory "packages/$($module.module_id)/$($pack.revision)/package-manifest.json"
    if ((Get-Sha256 $path) -ne $pack.revision) { throw 'Le manifeste du module actif diffère de son empreinte.' }
    [ordered]@{ id = $module.module_id; revision = $pack.revision }
})
if (-not $modules.Count) { throw 'Le candidat doit contenir un module.' }

if ($RemoteEndpoint) {
    if ($RemoteEndpoint.AddressFamily -ne [Net.Sockets.AddressFamily]::InterNetwork) {
        throw 'La recette directe attend une destination IPv4.'
    }
    $routes = @(Find-NetRoute -RemoteIPAddress $RemoteEndpoint.IPAddressToString |
        Where-Object { $_.CimClass.CimClassName -eq 'MSFT_NetRoute' })
} else {
    $routes = @(Get-NetRoute -AddressFamily IPv4 -DestinationPrefix '0.0.0.0/0' -PolicyStore ActiveStore)
}
$adapters = @(Get-NetAdapter -IncludeHidden)
$network = @(foreach ($route in $routes) {
    $adapter = $adapters | Where-Object ifIndex -eq $route.InterfaceIndex | Select-Object -First 1
    [ordered]@{
        interface = $route.InterfaceAlias
        adapter = $adapter.InterfaceDescription
        physical = $adapter.HardwareInterface
        medium = [string]$adapter.NdisPhysicalMedium
        gateway = $route.NextHop -ne '0.0.0.0'
    }
})
if (-not $network.Count) { throw 'Aucune route IPv4 exploitable.' }

[ordered]@{
    schema = 'forge.gate8.internet-qualification-context.v1'
    trial = $Trial
    role = $Role.ToLowerInvariant()
    observed_utc = [DateTimeOffset]::UtcNow.ToString('o')
    windows_version = (Get-CimInstance Win32_OperatingSystem).Version
    application_manifest_sha256 = $core.revision
    executables = $executables
    modules = $modules
    route_basis = if ($RemoteEndpoint) { 'IPv4 route selected for the supplied destination' } else { 'active IPv4 default routes' }
    route_interfaces = $network
} | ConvertTo-Json -Depth 6
