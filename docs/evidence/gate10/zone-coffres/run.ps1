param([int]$Width=1920,[int]$Frames=800,[string]$Tag='base',[switch]$Original,[switch]$NoShots,[string]$Quality='high',[string]$Levels='0,8,16,24,32,48,64,96,128,0',[int]$Period=140,[string]$Model='mixte')
$ErrorActionPreference='Stop'
$root=(Resolve-Path "$PSScriptRoot/../../../..").Path
$work=Join-Path $root '.build/tmp/zone-coffres'
$env:TEMP=$env:TMP=$work
$profile=& "$root/scripts/Get-ForgeTestAdapter.ps1" -Backend Vulkan | ConvertFrom-Json
foreach($item in $profile.nativeEnvironment.PSObject.Properties){
    [Environment]::SetEnvironmentVariable($item.Name,$item.Value,'Process')
}
$out=Join-Path $work $Tag
New-Item -ItemType Directory -Force $out | Out-Null
$env:FORGE_GAME_CAMERA_DIAGNOSTIC=Join-Path $out 'camera.json'
$env:FORGE_GAME_CAMERA_DIAGNOSTIC_ON_CAPTURE='1'
$env:ZONE_BENCH=$out
$env:ZONE_LEVELS=$Levels
$env:ZONE_MODEL=$Model
$env:ZONE_PERIOD=$Period
$env:FORGE_GAME_FRAME_TIMES='1'
$env:FORGE_GAME_PREWARM_CAPTURE='1'
if($NoShots){$env:ZONE_CAPTURE=$null}else{$env:ZONE_CAPTURE='1'}
$env:ZONE_ASSETS='E:/Test3D/coffre'
$env:RUST_LOG='warn,bevy_render::renderer=info'
$exe=if($Original){"$root/.build/cargo-target/debug/forge-module.exe"}else{"$work/zone.exe"}
$cache="$root/.build/tmp/g10-tidewater-micro/cache"
$height=$Width*9/16
& $exe --module "$root/.build/tmp/mot11-tidewater-fixed-clock.orpmod" --zone e620dd19-ead9-5913-a6d6-0f93109148c0 --cache $cache --save-root "$out/save" --capture "$out/game.png" --frames $Frames --resize-at-frame 60 --resize-width $Width --resize-height $height --default-quality $Quality --expected-head 6ecb995fed80a64fcd65cd86a7e06f2dd602b9b88d24bafe27e3cfde6ae9de4a --expected-archive-sha256 566c9599acbb39a583aba5a404fc33cef126729597a5ef00376af074dbd1b8ec 2>&1 | Tee-Object -FilePath "$out/run.log" | Select-Object -Last 8
if($LASTEXITCODE -ne 0){throw "Échec du banc ($LASTEXITCODE)"}
