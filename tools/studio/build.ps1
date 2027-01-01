param([string]$Root,[ValidateSet('check','build')][string]$Action,[string]$Bin,[switch]$Preview,[switch]$Stage)
$ErrorActionPreference='Stop'
if($Stage -and !$Preview -and $Action -eq "build"){
 & "$Root/build.ps1" -Stage
 return
}
$cmd=@($Action,'--bin',$Bin,'--color','never')
if($Preview){$cmd+=@('--features','editor')}
& "$PSScriptRoot/../cargo.ps1" -root $Root -command $cmd
