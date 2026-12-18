# Reproduce v0.1.3 from the exact v0.1.2 release and the pinned Intel SDK.
param([Parameter(Mandatory)][string]$PreviousZip,[Parameter(Mandatory)][string]$SdkZip,[Parameter(Mandatory)][string]$LauncherExe,[Parameter(Mandatory)][string]$OutputDir)
$ErrorActionPreference='Stop'
if((Get-FileHash -LiteralPath $PreviousZip).Hash -ne 'A9348AB4F9536A8433AA8D0A78308F4521BF19A602B923CB27DA4EBA6830B83B'){throw 'Unexpected v0.1.2 release archive'}
if((Get-FileHash -LiteralPath $SdkZip).Hash -ne '88B8A373F30E33F3558A77A93E634F11B8132FC3047EA1A8EDEEAD32B8471990'){throw 'Unexpected Intel SDK archive'}
if(!(Test-Path -LiteralPath $LauncherExe -PathType Leaf)){throw 'Build the v0.1.3 launcher first'}
$out=[IO.Path]::GetFullPath($OutputDir)
New-Item -ItemType Directory -Path $out -Force|Out-Null
$stage=Join-Path $out ('stage-'+[guid]::NewGuid().ToString('N'))
$zip=Join-Path $out 'Allan-LMB-v0.1.3-win64.zip'
if(Test-Path -LiteralPath $zip){throw 'Output archive already exists'}
Add-Type -AssemblyName System.IO.Compression.FileSystem
[IO.Compression.ZipFile]::ExtractToDirectory($PreviousZip,$stage)
$root=Join-Path $stage 'larp-more-better-v0.6.3-universal'
Copy-Item -LiteralPath $LauncherExe -Destination (Join-Path $root 'Allan LMB Launcher.exe') -Force
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'dependencies.ps1') -Destination (Join-Path $root 'bin/dependencies.ps1')
foreach($f in 'launcher.cmd','Check dependencies.cmd','DEPENDENCIES.md','UPDATES.md'){Copy-Item -LiteralPath (Join-Path $PSScriptRoot $f) -Destination $root -Force}
$xess=Join-Path $root 'bin/xess';New-Item -ItemType Directory -Path $xess|Out-Null
$archive=[IO.Compression.ZipFile]::OpenRead($SdkZip)
$map=@{'bin/libxess.dll'='libxess.dll';'bin/libxess_fg.dll'='libxess_fg.dll';'bin/libxell.dll'='libxell.dll';'LICENSE.txt'='LICENSE-XeSS.txt';'third-party-programs.txt'='third-party-programs.txt'}
try{foreach($n in $map.Keys){$e=$archive.GetEntry($n);if(!$e){throw "Missing SDK entry $n"};[IO.Compression.ZipFileExtensions]::ExtractToFile($e,(Join-Path $xess $map[$n]),$false)}}finally{$archive.Dispose()}
$commit=(git -C $PSScriptRoot rev-parse HEAD).Trim();if($LASTEXITCODE -ne 0 -or $commit -notmatch '^[a-f0-9]{40}$'){throw 'Unable to identify corresponding source commit'}
$channel=@{repository='LadrilloEnBici/Allan-LMB';installed='0.1.3'}|ConvertTo-Json
Set-Content -LiteralPath (Join-Path $root 'allan-lmb-channel.json') -Value $channel -Encoding utf8
$previous=Get-Content -LiteralPath (Join-Path $root 'BUILD.txt') -Raw
$build=$previous -replace '^Allan LMB v0\.1\.2 EXPERIMENTAL','Allan LMB v0.1.3 — Alan LMB V2' -replace '(?m)^corresponding_source=','engine_corresponding_source=' -replace '(?m)^Allan LMB Launcher\.exe\.sha256=.*$',''
$build+="`nlauncher_corresponding_source=$commit`nAllan LMB Launcher.exe.sha256=$((Get-FileHash -LiteralPath $LauncherExe).Hash.ToLowerInvariant())`nxess_sdk=3.0.2`nxess_sdk_sha256=88b8a373f30e33f3558a77a93e634f11b8132fc3047ea1a8edeead32b8471990`n"
Set-Content -LiteralPath (Join-Path $root 'BUILD.txt') -Value $build -Encoding utf8
Add-Content -LiteralPath (Join-Path $root 'THIRD-PARTY.txt') -Value "`nIntel XeSS SDK 3.0.2 runtime (unmodified, official Intel release). See bin/xess/LICENSE-XeSS.txt and bin/xess/third-party-programs.txt for copyrights and terms. https://github.com/intel/xess/releases/tag/v3.0.2"
$readme=Join-Path $root 'README-ALLAN.md';$text=(Get-Content -LiteralPath $readme -Raw).Replace('# Allan LMB - Experimental','# Alan LMB V2').Replace('Version 0.1.2 expands','Version 0.1.3 retains').Replace('Download the experimental Windows x64 portable ZIP','Download the Windows x64 portable ZIP').Replace('this prerelease is not a valid update payload','this portable release is eligible for the new complete-package updater (v0.1.3 and later)').Replace('Open `Allan LMB Launcher.exe` or `launcher.cmd`','Open `launcher.cmd` (checks WebView2 first)');$text+="`n## Dependencies and updates`n`nSee DEPENDENCIES.md and UPDATES.md. Intel XeSS 3.0.2 is bundled, and the launcher includes a dependency check and explicit repair. The two engine executables retain their original v0.1.2 checksums. The dedicated stable channel checks on startup and installs verified complete releases only after confirmation. Legacy v0.1.2 launchers require a one-time manual installation of v0.1.3.`n";Set-Content -LiteralPath $readme -Value $text -Encoding utf8
if(@(Get-Content -LiteralPath (Join-Path $root 'options.ini')|Where-Object{$_ -match '^updates\s*=\s*off\s*$'}).Count -ne 1){throw 'Native automatic updates must stay off'}
if(Get-ChildItem -LiteralPath $root -Directory -Recurse|Where-Object{$_.Name -match '^(logs|data|cache.*|saves|\.git)$'}){throw 'Unexpected player data or caches'}
$manifest=Join-Path $root 'SHA256SUMS.txt'
Get-ChildItem -LiteralPath $root -File -Recurse -Force|Where-Object{$_.FullName -ne $manifest}|Sort-Object FullName|ForEach-Object{"$((Get-FileHash -LiteralPath $_.FullName).Hash.ToLowerInvariant())  $($_.FullName.Substring($root.Length+1).Replace('\','/'))"}|Set-Content -LiteralPath $manifest -Encoding utf8
[IO.Compression.ZipFile]::CreateFromDirectory($root,$zip,[IO.Compression.CompressionLevel]::Optimal,$true)
"$((Get-FileHash -LiteralPath $zip).Hash.ToLowerInvariant())  $(Split-Path -Leaf $zip)"|Set-Content -LiteralPath (Join-Path $out 'SHA256SUMS.txt') -Encoding ascii
Write-Output $zip
