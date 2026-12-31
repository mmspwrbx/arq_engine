param([string]$root,[string[]]$command)
$ErrorActionPreference='Stop'
$saved=@{}
foreach($key in 'CARGO_HOME','CARGO_TARGET_DIR','CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER','CARGO_ENCODED_RUSTFLAGS','LIB'){
 $saved[$key]=[Environment]::GetEnvironmentVariable($key,'Process')
}
Push-Location -LiteralPath $root
try {
 $env:CARGO_HOME=Join-Path $root 'target/offline'
 $env:CARGO_TARGET_DIR=Join-Path $root 'target'
 $dir=Join-Path $root 'target/toolchain'
 $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=Join-Path $dir 'lld-link.exe'
 $env:LIB=Join-Path $dir 'lib'
 if(!(Test-Path "$dir/lib/entry.lib") -or !(Test-Path "$dir/lib/runtime.obj") -or
    (Get-Item "$PSScriptRoot/start.rs").LastWriteTime -gt (Get-Item "$dir/lib/runtime.obj").LastWriteTime -or
    (Get-Item "$PSScriptRoot/entry.rs").LastWriteTime -gt (Get-Item "$dir/lib/entry.lib").LastWriteTime){
   . "$PSScriptRoot/prepare.ps1"
   if($LASTEXITCODE){throw 'Failed to prepare linker'}
 }
 $flags=@("link-arg=$dir/lib/runtime.obj","link-arg=$dir/lib/entry.lib","link-arg=/include:_tls_used","link-arg=ucrtbase.lib","link-arg=vcruntime140.lib","link-arg=vcruntime140_1.lib","link-arg=/nodefaultlib:msvcrt")
 $env:CARGO_ENCODED_RUSTFLAGS=($flags|ForEach-Object {"-C$_"}) -join [char]31
 cargo @command --offline --release --locked
 if($LASTEXITCODE){throw 'cargo failed'}
}finally{
 Pop-Location
 foreach($key in $saved.Keys){[Environment]::SetEnvironmentVariable($key,$saved[$key],'Process')}
}
