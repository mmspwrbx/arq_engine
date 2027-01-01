param([Parameter(Mandatory)][string]$Root)
$ErrorActionPreference='Stop'
$out="$PSScriptRoot/../target/material-studio-phase2"
New-Item -ItemType Directory -Force $out | Out-Null
$fx="$env:windir/Microsoft.NET/Framework64/v4.0.30319"
$src='ProjectCore','MaterialArchive','MaterialGraph','MaterialCompiler','MaterialResources','SpirvInterface' | ForEach-Object {(Resolve-Path "$PSScriptRoot/studio/$_.cs").Path}
$refs='System.Web.Extensions','System.Windows.Forms','System.Drawing','System.Xaml','System.Xml','System.Core','System'|ForEach-Object {"/r:$fx/$_.dll"}
$refs+=@('PresentationCore','PresentationFramework','WindowsBase')|ForEach-Object {"/r:$fx/WPF/$_.dll"}
& "$fx/csc.exe" /nologo /target:exe /define:COOK /platform:x64 /optimize+ /utf8output "/out:$out/MaterialCook.exe" @refs @src
if($LASTEXITCODE){throw 'Material compiler build failed'}
& "$out/MaterialCook.exe" $Root
if($LASTEXITCODE){throw 'Material build failed. The previous pack has been retained.'}
