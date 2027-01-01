param([switch]$Run,[switch]$Test)
$ErrorActionPreference='Stop'
$root=(Resolve-Path "$PSScriptRoot/..").Path
$out="$root/target/editor-foundation"
New-Item -ItemType Directory -Force "$out/content/spv" | Out-Null
if($Test){ & "$PSScriptRoot/cargo.ps1" -root $root -command @('test','--features','editor') }
& "$PSScriptRoot/cargo.ps1" -root $root -command @('build','--features','editor','--bin','arq-editor')
Copy-Item -LiteralPath "$root/target/release/arq-editor.exe" -Destination "$out/ARQ Editor.exe"
foreach($shader in 'ui.v','ui.f','preview.v','preview.f'){
 Copy-Item -LiteralPath "$root/shaders/editor/$shader.spv" -Destination "$out/content/spv"
}
& "$out/ARQ Editor.exe" --build-assets
if($LASTEXITCODE){throw 'Editor asset build failed'}
if($Run){ & "$out/ARQ Editor.exe" }
