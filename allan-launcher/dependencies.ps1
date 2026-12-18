# Windows PowerShell 5.1 compatible. Only the portable package is modified by XeSS repair.
param([ValidateSet('Check','CheckJson','InstallXeSS','InstallMFG','Setup','Launch')][string]$Mode = 'Check')
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot # packaged at bin/dependencies.ps1
$bin = Join-Path $root 'bin'
$sdkUrl = 'https://github.com/intel/xess/releases/download/v3.0.2/XeSS_SDK_3.0.2.zip'
$sdkSha = '88B8A373F30E33F3558A77A93E634F11B8132FC3047EA1A8EDEEAD32B8471990'
$mfgUrl = 'https://github.com/dashdogy/MFG-Unlocker/releases/download/v1.7.3/MFGUnlocker-v1.7.3.zip'
$mfgSha = '004A22747FD00AA0EA906B5D9A6F2F7EF35578631B7F3849DA73CBA811CD1222'
$xessFiles = [ordered]@{'bin/libxess.dll'='libxess.dll';'bin/libxess_fg.dll'='libxess_fg.dll';'bin/libxell.dll'='libxell.dll';'LICENSE.txt'='LICENSE-XeSS.txt';'third-party-programs.txt'='third-party-programs.txt'}

function Get-WebViewVersion {
    $id = '{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
    foreach ($key in @("HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\$id", "HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\$id", "HKCU:\Software\Microsoft\EdgeUpdate\Clients\$id")) {
        $value = (Get-ItemProperty -LiteralPath $key -Name pv -ErrorAction SilentlyContinue).pv
        try { if ($value -and [version]$value -gt [version]'0.0.0.0') { return [string]$value } } catch { }
    }
    return ''
}

function New-Row([string]$name,[string[]]$paths,[bool]$required,[string]$action) {
    $missing = @($paths | Where-Object { !(Test-Path -LiteralPath (Join-Path $root $_) -PathType Leaf) })
    [pscustomobject]@{name=$name;ready=($missing.Count -eq 0);required=$required;detail=$(if($missing.Count){'Missing: '+($missing -join ', ')}else{'Present'});action=$action}
}

function Get-Report {
    $rows = @(
        (New-Row 'LMB engine and launch scripts' @('bin/larp.exe','bin/larp-znver5.exe','bin/launch.ps1','bin/setup.ps1','bin/tracks.ps1','bin/gamesettings.ps1','bin/settings-template.ini','options.ini','Allan LMB Launcher.exe') $true 'Re-extract the verified portable release.'),
        (New-Row 'DirectX Agility SDK' @('bin/D3D12/D3D12Core.dll','bin/D3D12/d3d12SDKLayers.dll') $true 'Re-extract the verified portable release.'),
        (New-Row 'Visual C++ and SDL3' @('bin/msvcp140.dll','bin/vcruntime140.dll','bin/vcruntime140_1.dll','bin/SDL3.dll') $true 'Re-extract the verified portable release.'),
        (New-Row 'NVIDIA DLSS / Ray Reconstruction / FG' @('bin/dlss/nvngx_dlss.dll','bin/dlss/nvngx_dlssd.dll','bin/dlss/nvngx_dlssg.dll') $false 'Re-extract the verified portable release.'),
        (New-Row 'NVIDIA Streamline / Reflex' @('bin/streamline/sl.interposer.dll','bin/streamline/sl.common.dll','bin/streamline/sl.dlss.dll','bin/streamline/sl.dlss_g.dll','bin/streamline/sl.reflex.dll','bin/streamline/sl.pcl.dll','bin/streamline/nvngx_dlss.dll','bin/streamline/nvngx_dlssg.dll') $false 'Re-extract the verified portable release.'),
        (New-Row 'AMD FSR / Frame Generation' @('bin/fsr/amd_fidelityfx_loader_dx12.dll','bin/fsr/amd_fidelityfx_upscaler_dx12.dll','bin/fsr/amd_fidelityfx_framegeneration_dx12.dll') $false 'Re-extract the verified portable release.'),
        (New-Row 'Intel XeSS / XeFG / XeLL' @($xessFiles.Values | ForEach-Object { 'bin/xess/'+$_ }) $false 'Repair with the pinned official Intel SDK.'),
        (New-Row 'External MFG Unlocker (experimental)' @('bin/mfg/MFGUnlocker.dll') $false 'Optional. Install verified dashdogy v1.7.3; enable MFG only for an explicit test.') ,
        (New-Row 'DittoSR (optional external)' @('bin/dittosr/amd_fidelityfx_dx12.dll') $false 'Not bundled; only needed for the optional DittoSR backend.')
    )
    $wv = Get-WebViewVersion
    $rows += [pscustomobject]@{name='Microsoft WebView2';ready=[bool]$wv;required=$true;detail=$(if($wv){$wv}else{'Not registered'});action='Install the official Microsoft Evergreen runtime via Setup.'}
    return $rows
}

function Assert-SafeDirectory([string]$path) {
    if (Test-Path -LiteralPath $path) {
        $item = Get-Item -LiteralPath $path -Force
        if (!$item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw "Unsafe directory: $path" }
    }
}

function Download-Official([string]$uri,[string]$path,[int]$timeout) {
    # curl is included in supported modern Windows builds and honours configured network proxies.
    $curl = Join-Path $env:SystemRoot 'System32\curl.exe'
    if(Test-Path -LiteralPath $curl -PathType Leaf){
        & $curl --fail --location --silent --show-error --connect-timeout 20 --max-time $timeout --output $path $uri
        if($LASTEXITCODE -ne 0){throw "Official download failed (curl exit $LASTEXITCODE)."}
    }else{
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
        $ProgressPreference='SilentlyContinue'
        Invoke-WebRequest -Uri $uri -OutFile $path -UseBasicParsing -TimeoutSec $timeout
    }
}

function Install-Xess {
    if (Get-Process -Name 'larp','larp-znver5','larp-alderlake','larp-diag','larp-bench' -ErrorAction SilentlyContinue) { throw 'Close the game first.' }
    $lock = New-Object System.Threading.Mutex($false,'Local\larp-start')
    $held = $false
    $stage = $null; $backup = $null
    try {
        try { $held = $lock.WaitOne(0) } catch [System.Threading.AbandonedMutexException] { $held = $true }
        if (!$held) { throw 'The engine is running or starting. Close it first.' }
        Assert-SafeDirectory $root; Assert-SafeDirectory $bin
        $dest = Join-Path $bin 'xess'; Assert-SafeDirectory $dest
        $stage = Join-Path $bin ('.xess-repair-'+[guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Path $stage | Out-Null
        $zip = Join-Path $stage 'sdk.zip'; $payload = Join-Path $stage 'payload'
        New-Item -ItemType Directory -Path $payload | Out-Null
        Download-Official $sdkUrl $zip 900
        if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $sdkSha) { throw 'Intel SDK SHA-256 mismatch; nothing was installed.' }
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $archive=[IO.Compression.ZipFile]::OpenRead($zip)
        try {
            foreach($name in $xessFiles.Keys) {
                $entry=@($archive.Entries | Where-Object {$_.FullName.Replace('\','/') -ceq $name})
                if($entry.Count -ne 1 -or $entry[0].Length -le 0 -or $entry[0].Length -gt 150MB){throw "Invalid SDK entry: $name"}
                [IO.Compression.ZipFileExtensions]::ExtractToFile($entry[0],(Join-Path $payload $xessFiles[$name]),$false)
            }
        } finally {$archive.Dispose()}
        if (Test-Path -LiteralPath $dest) {
            $backup=Join-Path $bin ('xess-backup-'+[guid]::NewGuid().ToString('N'))
            Move-Item -LiteralPath $dest -Destination $backup
        }
        try { Move-Item -LiteralPath $payload -Destination $dest }
        catch { if($backup -and !(Test-Path -LiteralPath $dest)){Move-Item -LiteralPath $backup -Destination $dest};throw }
        Write-Output 'Intel XeSS SDK 3.0.2 verified and installed. Any previous XeSS folder was retained as a backup.'
    } finally {
        # Only remove our uniquely named staging folder, never existing runtime files.
        if($stage -and (Test-Path -LiteralPath $stage)){ $resolved=(Resolve-Path -LiteralPath $stage).Path; if((Split-Path -Parent $resolved) -eq (Resolve-Path -LiteralPath $bin).Path -and (Split-Path -Leaf $resolved) -like '.xess-repair-*'){Remove-Item -LiteralPath $resolved -Recurse -Force} }
        if($held){$lock.ReleaseMutex()};$lock.Dispose()
    }
}

function Install-Mfg {
    if (Get-Process -Name 'larp','larp-znver5','larp-alderlake','larp-diag','larp-bench' -ErrorAction SilentlyContinue) { throw 'Close the game first.' }
    $lock = New-Object System.Threading.Mutex($false,'Local\larp-start')
    $held=$false; $stage=$null
    try {
        try { $held=$lock.WaitOne(0) } catch [System.Threading.AbandonedMutexException] { $held=$true }
        if(!$held){throw 'Close the game first.'}
        Assert-SafeDirectory $root; Assert-SafeDirectory $bin
        $dest=Join-Path $bin 'mfg'; Assert-SafeDirectory $dest
        if(!(Test-Path -LiteralPath $dest)){New-Item -ItemType Directory -Path $dest|Out-Null}
        $stage=Join-Path $bin ('.mfg-repair-'+[guid]::NewGuid().ToString('N')); New-Item -ItemType Directory -Path $stage|Out-Null
        $zip=Join-Path $stage 'mfg.zip'; Download-Official $mfgUrl $zip 180
        if((Get-FileHash -LiteralPath $zip).Hash -ne $mfgSha){throw 'Official MFG archive hash mismatch; nothing installed.'}
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $archive=[IO.Compression.ZipFile]::OpenRead($zip)
        try {
            $entry=@($archive.Entries|Where-Object {$_.FullName -ceq 'MFGUnlocker.dll'})
            if($entry.Count -ne 1 -or $entry[0].Length -ne 15880704){throw 'Unexpected release payload'}
            $payload=Join-Path $stage 'MFGUnlocker.dll'; [IO.Compression.ZipFileExtensions]::ExtractToFile($entry[0],$payload,$false)
        } finally {$archive.Dispose()}
        $dll=Join-Path $dest 'MFGUnlocker.dll'; $backup=$null
        if(Test-Path -LiteralPath $dll){$file=Get-Item -LiteralPath $dll -Force;if($file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)){throw 'Unsafe existing MFG DLL'};$backup=Join-Path $dest ('MFGUnlocker-backup-'+[guid]::NewGuid().ToString('N')+'.bak');Move-Item -LiteralPath $dll -Destination $backup}
        try {Move-Item -LiteralPath $payload -Destination $dll} catch {if($backup -and !(Test-Path -LiteralPath $dll)){Move-Item -LiteralPath $backup -Destination $dll};throw}
        Write-Output 'Verified MFG Unlocker v1.7.3 installed. Not enabled automatically. Select MFG Unlocker On and DLSS 3x/4x for an experimental test. Upstream: dashdogy/MFG-Unlocker.'
    } finally {
        if($stage -and (Test-Path -LiteralPath $stage)){$resolved=(Resolve-Path -LiteralPath $stage).Path;if((Split-Path -Parent $resolved) -eq (Resolve-Path -LiteralPath $bin).Path -and (Split-Path -Leaf $resolved) -like '.mfg-repair-*'){Remove-Item -LiteralPath $resolved -Recurse -Force}}
        if($held){$lock.ReleaseMutex()};$lock.Dispose()
    }
}

function Install-WebView {
    # Evergreen installer is maintained by Microsoft; verify its signature before execution.
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ('Allan-WebView2-'+[guid]::NewGuid().ToString('N')+'.exe')
    try {
        Download-Official 'https://go.microsoft.com/fwlink/p/?LinkId=2124703' $tmp 120
        $sig=Get-AuthenticodeSignature -LiteralPath $tmp
        if($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch '(^|,\s*)CN=Microsoft Corporation(,|$)'){throw 'Microsoft installer signature was not verified.'}
        $proc=Start-Process -FilePath $tmp -ArgumentList '/install' -Wait -PassThru
        if($proc.ExitCode -ne 0 -or !(Get-WebViewVersion)){throw "WebView2 installation not verified (exit $($proc.ExitCode))."}
    } finally { if(Test-Path -LiteralPath $tmp){Remove-Item -LiteralPath $tmp -Force} }
}

try {
    if($Mode -eq 'InstallXeSS'){Install-Xess; exit 0}
    if($Mode -eq 'InstallMFG'){Install-Mfg; exit 0}
    $report=@(Get-Report)
    if($Mode -eq 'CheckJson'){ConvertTo-Json -InputObject $report -Depth 4 -Compress;exit 0}
    if($Mode -ne 'Launch'){$report | Format-Table name,ready,required,detail -AutoSize | Out-Host}
    if($Mode -in @('Setup','Launch')){
        if(!(Get-WebViewVersion)){
            Write-Host 'Microsoft WebView2 is missing. This is required for the Allan desktop launcher.'
            if((Read-Host 'Download and install the signed official Microsoft runtime? [y/N]') -match '^(y|yes)$'){Install-WebView}else{if($Mode -eq 'Launch'){exit 1}}
        }
        if($Mode -eq 'Setup' -and !($report|Where-Object {$_.name -eq 'Intel XeSS / XeFG / XeLL'}).ready){
            if((Read-Host 'Download and repair Intel XeSS SDK 3.0.2? [y/N]') -match '^(y|yes)$'){Install-Xess}
        }
        $report=@(Get-Report)
    }
    if(@($report|Where-Object {$_.required -and !$_.ready}).Count){Write-Host 'Required components missing. Run Check dependencies.cmd or re-extract the official ZIP.';exit 1}
    exit 0
} catch { [Console]::Error.WriteLine($_.Exception.Message); exit 1 }
