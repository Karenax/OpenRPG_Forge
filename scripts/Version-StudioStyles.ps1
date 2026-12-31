# WebView2 windows may reuse a previous stylesheet while loading new HTML.
# Keep Trunk's filenames and integrity attributes, but key the request by content.
[CmdletBinding()]
param([string]$Output = $env:TRUNK_STAGING_DIR)
$ErrorActionPreference = 'Stop'
if (-not $Output) { throw 'Missing Studio frontend directory.' }
$index = Join-Path $Output 'index.html'
$html = [IO.File]::ReadAllText($index)
foreach ($name in 'styles.css','authoring_gold.css','asset_library.css','asset_import.css','creation_compass.css') {
    if ($name -eq 'creation_compass.css' -and !$html.Contains('/creation_compass.css')) { continue }
    $file = Join-Path $Output $name
    $digest = [Security.Cryptography.SHA384]::HashData([IO.File]::ReadAllBytes($file))
    $integrity = 'sha384-' + [Convert]::ToBase64String($digest)
    $pattern = '<link\b[^>]*\bhref="/' + [regex]::Escape($name) + '(?:\?v=[0-9A-Fa-f]+)?"[^>]*>'
    $links = [regex]::Matches($html, $pattern)
    if ($links.Count -ne 1 -or -not $links[0].Value.Contains('integrity="' + $integrity + '"')) {
        throw "Invalid or missing Trunk stylesheet integrity for $name"
    }
    $version = [Convert]::ToHexString($digest).Substring(0, 24)
    $link = $links[0].Value
    $html = $html.Replace($link, ($link -replace 'href="[^"]+"', ('href="/' + $name + '?v=' + $version + '"')))
}
[IO.File]::WriteAllText($index, $html, [Text.UTF8Encoding]::new($false))
