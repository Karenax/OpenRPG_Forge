param([int]$Width=1920,[int]$Frames=100,[switch]$Confirmation,[switch]$Joueur,[switch]$BevySeul)
$ErrorActionPreference='Stop'
$root=(Resolve-Path "$PSScriptRoot/../../../..").Path
$work=Join-Path $root '.build/tmp/banc-coffres'
New-Item -ItemType Directory -Force $work | Out-Null
$env:TEMP=$env:TMP=$work
foreach($name in 'three','blender','relief'){
    if(!(Test-Path "$work/$name.glb")){Copy-Item -LiteralPath "E:/Test3D/coffre/$name.glb" -Destination $work}
}
$profile=& "$root/scripts/Get-ForgeTestAdapter.ps1" -Backend Vulkan | ConvertFrom-Json
foreach($item in $profile.nativeEnvironment.PSObject.Properties){
    [Environment]::SetEnvironmentVariable($item.Name,$item.Value,'Process')
}
$env:RUST_LOG='warn,bevy_render::renderer=info'
if($BevySeul){$env:FORGE_BANC_BEVY_SEUL='1'}else{$env:FORGE_BANC_BEVY_SEUL=$null}
$exe=Join-Path $root '.build/cargo-target/debug/examples/banc_coffres.exe'
if(!(Test-Path $exe)){throw 'Compiler le banc avec cargo build -p forge_engine --features qualification --example banc_coffres.'}
if($Joueur -and $Confirmation){throw 'Choisir un seul parcours.'}
if($Confirmation -and !$BevySeul){throw 'Le contrôle de confirmation utilise -BevySeul.'}
$mode=if($Joueur){'joueur'}elseif($Confirmation){'confirmation'}else{'base'}
$tag=if($BevySeul){if($Confirmation){'confirm'}else{'joueur'}}elseif($Joueur){'forge'}else{'repeat'}
& $exe $Width $Frames $work $mode | Tee-Object -FilePath "$work/$Width-$tag.txt"
if($LASTEXITCODE -ne 0){throw "Échec du banc ($LASTEXITCODE)"}
