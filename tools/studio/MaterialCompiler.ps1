param([string]$Library,[switch]$Swatch)
$ErrorActionPreference='Stop'
try {
 $files=@('surface.f.glsl')
 if($Swatch){$files+='surface.v.glsl'}
 & "$PSScriptRoot/../shaders.ps1" -Library $Library -Sources $files
} catch {
 [Console]::Error.WriteLine($_.Exception.GetBaseException().Message)
 exit 1
}
