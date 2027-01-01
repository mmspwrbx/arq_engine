# Both kits use an explicit file list. Never promote arbitrary contents of target/.
# Runtime-discovered files left by a previous build can change what Play loads.
# Preserve unknown files and require explicit review instead of deleting them.
function Assert-KitContents([string]$Base,[string[]]$Names) {
  if(!(Test-Path -LiteralPath $Base)){return}
  $dirs=[Collections.Generic.Stack[string]]::new()
  $dirs.Push([IO.Path]::GetFullPath($Base))
  $prefix=$dirs.Peek().Length+1
  while($dirs.Count){
    $dir=$dirs.Pop()
    if((Get-Item -LiteralPath $dir -Force).Attributes -band [IO.FileAttributes]::ReparsePoint){throw "Linked path $dir"}
    foreach($item in Get-ChildItem -LiteralPath $dir -Force){
      if($item.Attributes -band [IO.FileAttributes]::ReparsePoint){throw "Linked path $($item.FullName)"}
      if($item.PSIsContainer){$dirs.Push($item.FullName);continue}
      $rel=$item.FullName.Substring($prefix).Replace('\','/')
      if($rel -notin $Names){throw "Review unexpected kit file before continuing: $($item.FullName)"}
    }
  }
}
function Write-CandidateManifest([string]$Root,[string[]]$Names) {
  Assert-KitContents "$Root/target/candidate" $Names
  $files=foreach($name in $Names){
    $item=Get-Item -LiteralPath "$Root/target/candidate/$name"
    [pscustomobject]@{Name=$name;SHA256=(Get-FileHash -LiteralPath $item.FullName).Hash}
  }
  $files | ConvertTo-Json | Set-Content -LiteralPath "$Root/target/candidate-files.json" -Encoding UTF8
}
function Install-Candidate([string]$Root,[string]$Entry) {
  $src="$Root/target/candidate"
  $dest=Join-Path $Root 'dist'
  $files=Get-Content -Raw -LiteralPath "$Root/target/candidate-files.json" | ConvertFrom-Json
  if($files.Name -notcontains $Entry){throw "Missing candidate $Entry"}
  if(Get-Process -ErrorAction SilentlyContinue | Where-Object {$_.Path -like "$dest\*"}){
    throw "Close the running dist application and retry"
  }
  Assert-KitContents $src $files.Name
  Assert-KitContents $dest $files.Name
  $seen=@{}
  foreach($file in $files){
    $name=$file.Name
    if($name -notmatch '^[\w. -]+(/[\w. -]+)*$' -or $name -match '(^|/)\.{1,2}(/|$)' -or $seen.ContainsKey($name)){throw "Invalid entry $name"}
    $seen[$name]=$true
    foreach($base in $src,$dest){
      $path=$base
      foreach($part in @('')+($name.Split('/'))){
        if($part){$path=Join-Path $path $part}
        if((Test-Path -LiteralPath $path) -and ((Get-Item -Force -LiteralPath $path).Attributes -band [IO.FileAttributes]::ReparsePoint)){throw "Linked path $path"}
      }
    }
    if((Get-FileHash -LiteralPath "$src/$name").Hash -ne $file.SHA256){throw "Rebuild changed candidate $name"}
  }
  # Check all inputs before modifying the installation. Keep unrelated files intact.
  foreach($file in ($files | Sort-Object {$_.Name -eq $Entry})){
    $name=$file.Name
    $path=Join-Path $dest $name
    if((Test-Path -LiteralPath $path) -and (Get-FileHash -LiteralPath $path).Hash -eq $file.SHA256){continue}
    [void][IO.Directory]::CreateDirectory((Split-Path $path -Parent))
    $temp=Join-Path (Split-Path $src -Parent) ([guid]::NewGuid().ToString()+'.install')
    try {
      Copy-Item -LiteralPath "$src/$name" -Destination $temp
      if((Get-FileHash -LiteralPath $temp).Hash -ne $file.SHA256){throw "Candidate changed during install: $name"}
      if(Test-Path -LiteralPath $path){[IO.File]::Replace($temp,$path,[NullString]::Value)}else{[IO.File]::Move($temp,$path)}
    } finally {
      if(Test-Path -LiteralPath $temp){Remove-Item -LiteralPath $temp}
    }
  }
  Write-Output "Installed $dest/$Entry ($($files.Count) files)"
}
