# Legacy command, same editor kit as build.ps1.
param([switch]$Run,[switch]$Test)
$ErrorActionPreference='Stop'
if($Test){& "$PSScriptRoot/../build.ps1" -Test}
& "$PSScriptRoot/studio.ps1" -Run:$Run
