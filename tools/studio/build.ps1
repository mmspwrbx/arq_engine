param([string]$Root,[ValidateSet('check','build')][string]$Action,[string]$Bin,[switch]$Preview)
$ErrorActionPreference='Stop'
$cmd=@($Action,'--bin',$Bin,'--color','never')
if($Preview){$cmd+=@('--features','editor')}
& "$PSScriptRoot/../cargo.ps1" -root $Root -command $cmd
