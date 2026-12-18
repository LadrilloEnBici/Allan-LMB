# Tests Allan-specific launch decisions without running the title or loading DLLs.
using namespace System.Management.Automation.Language
$ErrorActionPreference='Stop'
$launch=Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'packaging/frontier-launcher/bin/launch.ps1'
$tokens=$null;$errors=$null;$ast=[Parser]::ParseFile($launch,[ref]$tokens,[ref]$errors)
if($errors.Count){throw ($errors -join '; ')}
foreach($name in 'Resolve-FrameGeneratorGuard','Set-FrameGenerationEnvironment','Set-DisplayAndInputEnvironment'){
    $fn=$ast.Find({param($n)$n -is [FunctionDefinitionAst] -and $n.Name -eq $name},$true)
    if(!$fn){throw "Missing $name"}
    . ([scriptblock]::Create($fn.Extent.Text))
}
function Assert-Equal($expected,$actual){if($expected -ne $actual){throw "Expected [$expected], got [$actual]"}}
function Get-GameFrameGenSettings { $script:game }
function Get-MenuMfgUnlocker {''}
function Test-MfgUnlockerDll {$script:hasDll}
function Find-MfgUnlockerDll {if($script:hasDll){'MFGUnlocker.dll'}}
function Get-MfgUnlockerConflict {''}
function Test-Streamline {$true}
function Clear-Fg {
    foreach($v in 'LARP_FRAME_GENERATOR','LARP_FRAME_GENERATION','LARP_FG_BACKEND','LARP_XESS_FG','LARP_MFG_UNLOCKER','LARP_MFG_UNLOCKER_DLL','LARP_FRAME_WARP') {
        [Environment]::SetEnvironmentVariable($v,$null)
    }
}
$env:ALLAN_LMB_EXPLICIT_GRAPHICS='1'
$overrides=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
$opts=@{mfg_unlocker='on';dlss_unlocked='off';streamline='on';letterbox='on'}
$gpu='NVIDIA GeForce RTX 2060 SUPER'
$script:hasDll=$false
try {
    foreach($factor in '3x','4x'){
        Clear-Fg
        $script:game=@{FrameGeneration=$factor;FrameGenerator='mvfg'}
        $env:LARP_FRAME_GENERATION=$factor;$env:LARP_FRAME_GENERATOR='mvfg';$env:LARP_MFG_UNLOCKER='1'
        Set-FrameGenerationEnvironment $opts '' $PSScriptRoot $gpu $false $overrides
        Assert-Equal 'native' $env:LARP_FG_BACKEND;Assert-Equal '0' $env:LARP_MFG_UNLOCKER
        Assert-Equal $factor $env:LARP_FRAME_GENERATION
    }
    Clear-Fg
    $script:game=@{FrameGeneration='4x';FrameGenerator='default'}
    $env:LARP_MFG_UNLOCKER='1'
    Set-FrameGenerationEnvironment $opts '' $PSScriptRoot $gpu $false $overrides
    Assert-Equal 'mvfg' $env:LARP_FRAME_GENERATOR;Assert-Equal 'native' $env:LARP_FG_BACKEND
    Clear-Fg
    $script:hasDll=$true;$script:game=@{FrameGeneration='4x';FrameGenerator='dlss'};$env:LARP_MFG_UNLOCKER='1'
    Set-FrameGenerationEnvironment $opts '' $PSScriptRoot $gpu $false $overrides
    Assert-Equal 'streamline' $env:LARP_FG_BACKEND;Assert-Equal '1' $env:LARP_MFG_UNLOCKER
    Clear-Fg
    $script:game=@{FrameGeneration='off';FrameGenerator='default'};$env:LARP_XESS_FG='3'
    Set-FrameGenerationEnvironment $opts '' $PSScriptRoot $gpu $true $overrides
    Assert-Equal '2' $env:LARP_XESS_FG;Assert-Equal '0' $env:LARP_MFG_UNLOCKER
    Set-DisplayAndInputEnvironment $opts
    Assert-Equal 'on' $env:LARP_NO_LETTERBOX
    $opts.letterbox='off';Set-DisplayAndInputEnvironment $opts
    Assert-Equal 'off' $env:LARP_NO_LETTERBOX
    $branch=$ast.Find({param($n)$n -is [IfStatementAst] -and $n.Extent.Text.StartsWith('if ($resolution -in $listed)')},$true)
    if(!$branch){throw 'Missing resolution router'}
    $route=[scriptblock]::Create($branch.Extent.Text)
    $listed=@('3840x2160','2560x1440','1920x1080','1664x936','1280x720')
    $allanExplicitSize=$true;$SeriesS=$false;$opt=@{resolution='1920x1080'};$resolution='1920x1080'
    . $route;Assert-Equal '1920x1080' $resolution
    foreach($size in '2560x1080','3840x1600'){
        $resolution=$size;$env:ALLAN_LMB_EXTENDED_ULTRAWIDE='1';. $route;Assert-Equal $size $resolution
        $env:ALLAN_LMB_EXTENDED_ULTRAWIDE='0';$rejected=$false;try{. $route}catch{$rejected=$true};Assert-Equal $true $rejected
    }
    $env:ALLAN_LMB_EXTENDED_ULTRAWIDE='1';$SeriesS=$true;$resolution='3440x1440';$rejected=$false;try{. $route}catch{$rejected=$true};Assert-Equal $true $rejected
    Remove-Item Env:ALLAN_LMB_EXTENDED_ULTRAWIDE -ErrorAction SilentlyContinue
    Write-Output 'PASS: explicit MVFG x3/x4, missing MFG fallback, external DLSS MFG, XeSS cap, letterbox, ultrawide routing and profile guard.'
} finally { Clear-Fg;Remove-Item Env:ALLAN_LMB_EXPLICIT_GRAPHICS,Env:LARP_NO_LETTERBOX -ErrorAction SilentlyContinue }
