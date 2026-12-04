# Gate 3 campaign storage. Sources and proof chains stay hash-pinned;
# generated evidence can use the current checkout proof directory.
function Assert-Gate3ProofPath {
    param(
        [Parameter(Mandatory)][string]$LiteralPath,
        [Parameter(Mandatory)][string]$Description
    )
    $full = [IO.Path]::GetFullPath($LiteralPath)
    $privateEvidence = ([IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..\Preuves-et-analyses\actives\gate3-rejeu')) + '\')
    if ($full.StartsWith('E:\', [StringComparison]::OrdinalIgnoreCase)) {
        Assert-DriveEPath -LiteralPath $full -Description $Description
    }
    elseif (-not $full.StartsWith($privateEvidence, [StringComparison]::OrdinalIgnoreCase)) {
        throw "$Description must be on E: or beneath $privateEvidence"
    }
    Assert-NoExistingReparseAncestor -LiteralPath $full -Description $Description
}
