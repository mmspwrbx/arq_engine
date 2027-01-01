param([switch]$Run,[switch]$ShellOnly,[string]$MaterialTest)
$ErrorActionPreference='Stop'
$root=(Resolve-Path "$PSScriptRoot/..").Path
$out=if($MaterialTest){"$root/target/editor-tests"}else{"$root/target/candidate"}
New-Item -ItemType Directory -Force "$out/content/spv" | Out-Null
if(!$ShellOnly -and !$MaterialTest){
 & "$PSScriptRoot/cargo.ps1" -root $root -command @('build','--features','editor','--bin','arq-editor')
 Copy-Item "$root/target/release/arq-editor.exe" "$out/ARQ.Host.exe"
 Copy-Item "$root/shaders/editor/*.spv" "$out/content/spv"
 & "$out/ARQ.Host.exe" --build-assets
 if($LASTEXITCODE){throw 'Asset build failed'}
}
$package="$root/target/toolchain/editor/AvalonEdit.nupkg"
New-Item -ItemType Directory -Force "$root/target/toolchain/editor" | Out-Null
if(!(Test-Path -LiteralPath $package)){
 Invoke-WebRequest -UseBasicParsing -Uri 'https://api.nuget.org/v3-flatcontainer/avalonedit/6.3.1.120/avalonedit.6.3.1.120.nupkg' -OutFile $package
}
if((Get-FileHash $package).Hash -ne '8AC3E5AA2BB6178D92CBE72C7900A683FAB0AEE66A8EAFA481611C444DBEE3E3'){throw 'AvalonEdit checksum mismatch'}
Add-Type -AssemblyName System.IO.Compression.FileSystem
$pkg=[IO.Compression.ZipFile]::OpenRead($package)
try {
 $dll="$out/ICSharpCode.AvalonEdit.dll"
 # Keep a running editor's verified dependency mapped during headless tests.
 if(!(Test-Path -LiteralPath $dll) -or (Get-FileHash $dll).Hash -ne 'B0032716709359F7361D5A2DDC8E2AD457A1448A093FB4900E0336312B0A10C7'){
  [IO.Compression.ZipFileExtensions]::ExtractToFile($pkg.GetEntry('lib/net462/ICSharpCode.AvalonEdit.dll'),$dll,$true)
 }
}finally{$pkg.Dispose()}
$fx="$env:windir/Microsoft.NET/Framework64/v4.0.30319"
$refs=@('System.Web.Extensions','System.Windows.Forms','System.Drawing','System.Xaml','System.Xml','System.Core','System')|ForEach-Object {"/r:$fx/$_.dll"}
$refs+=@('PresentationCore','PresentationFramework','WindowsBase','WindowsFormsIntegration')|ForEach-Object {"/r:$fx/WPF/$_.dll"}
$refs+=Get-ChildItem "$PSScriptRoot/studio/icons/*.svg","$PSScriptRoot/studio/ARQ.svg" | ForEach-Object {"/resource:$($_.FullName),$($_.Name)"}
Copy-Item "$PSScriptRoot/studio/icons/LICENSE.txt" "$out/Godot-LICENSE.txt"
Copy-Item "$PSScriptRoot/studio/AvalonEdit-LICENSE.txt" "$out/"
$src=(Get-ChildItem "$PSScriptRoot/studio/*.cs").FullName
if($MaterialTest){
 $src+=(Resolve-Path "$root/tests/MaterialStudio.cs").Path
 & "$fx/csc.exe" /nologo /target:exe /main:StudioTests /platform:x64 /optimize+ /utf8output "/out:$out/MaterialTests.exe" "/r:$out/ICSharpCode.AvalonEdit.dll" @refs @src
 if($LASTEXITCODE){throw "Material tests compilation failed"}
 & "$out/MaterialTests.exe" $MaterialTest
 if($LASTEXITCODE){throw "Material tests failed"}
 return
}
& "$fx/csc.exe" /nologo /target:winexe /platform:x64 /optimize+ /utf8output "/win32manifest:$PSScriptRoot/studio/app.manifest" "/out:$out/ARQ Editor.exe" "/r:$out/ICSharpCode.AvalonEdit.dll" @refs @src
if($LASTEXITCODE){throw 'Studio compilation failed'}
if(!$ShellOnly){
 . "$PSScriptRoot/distribution.ps1"
 $names=@("ARQ Editor.exe","ARQ.Host.exe","ICSharpCode.AvalonEdit.dll","AvalonEdit-LICENSE.txt","Godot-LICENSE.txt","content/assets.vk")
 $names+=Get-ChildItem "$root/shaders/editor/*.spv" -File|ForEach-Object {"content/spv/$($_.Name)"}
 Write-CandidateManifest $root $names
}
if($Run){ & "$out/ARQ Editor.exe" }
