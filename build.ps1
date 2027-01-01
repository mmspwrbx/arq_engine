[CmdletBinding(DefaultParameterSetName="Build")]
param([Parameter(ParameterSetName="Test")][switch]$Test,[Parameter(ParameterSetName="Install")][switch]$Install)
$ErrorActionPreference="Stop"
if($Install){
 . "$PSScriptRoot/tools/distribution.ps1"
 Install-Candidate $PSScriptRoot "ARQ Editor.exe"
 return
}
$cmd=if($Test){@("test","--features","editor")}else{@("build","--lib","--examples")}
& "$PSScriptRoot/tools/cargo.ps1" -root $PSScriptRoot -command $cmd
if(!$Test){ & "$PSScriptRoot/tools/studio.ps1" }
