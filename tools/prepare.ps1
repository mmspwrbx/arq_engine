$ErrorActionPreference='Stop'
New-Item -ItemType Directory "$dir/lib" -Force | Out-Null
Copy-Item "$(rustc --print sysroot)/lib/rustlib/x86_64-pc-windows-msvc/bin/rust-lld.exe" "$dir/lld-link.exe" -Force
node "$PSScriptRoot/imports.cjs" "$dir/lib"
if($LASTEXITCODE){throw 'DLL import generation failed'}
foreach ($d in Get-ChildItem "$dir/lib/*.def") {
 & "$dir/lld-link.exe" /lib /machine:x64 "/def:$($d.FullName)" "/out:$dir/lib/$($d.BaseName).lib"
 if($LASTEXITCODE){throw "lib $d"}
}
rustc --emit=obj --crate-type=lib -C panic=abort -O "$PSScriptRoot/start.rs" -o "$dir/lib/runtime.obj"
if($LASTEXITCODE){throw 'runtime'}
# Archive the EXE entry point separately. DLL links must never resolve main.
rustc --emit=obj --crate-type=lib -C panic=abort -O "$PSScriptRoot/entry.rs" -o "$dir/lib/entry.obj"
if($LASTEXITCODE){throw 'entry'}
& "$dir/lld-link.exe" /lib /machine:x64 "/out:$dir/lib/entry.lib" "$dir/lib/entry.obj"
