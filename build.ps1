param([switch]$Test)
$ErrorActionPreference="Stop"
$cmd=if($Test){@("test","--lib","--tests")}else{@("build","--lib","--examples")}
& "$PSScriptRoot/tools/cargo.ps1" -root $PSScriptRoot -command $cmd
