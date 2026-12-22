# The card's time by program, from the logs of two or more timing runs, side by side.
#
# A timing run is the diagnostics build (cargo build --profile diag -p larp --features diagnostics) with
# LARP_GPU_TIMING=1 and LARP_D3D12_DRED=1, standing still at one spot for about a minute. It sends one list
# at a time, so its frame rate means nothing: only the times of the programs do.
#
#   powershell -ExecutionPolicy Bypass -File tools\gpu-cost.ps1 stock.log high.log full.log
#
# Each number is the median of the last reports of its log (-Last), in ms a frame. A program outside a
# report's 40 slowest counts as 0 there. Sorted by the largest difference from the first log.
param(
    [Parameter(Mandatory, Position = 0, ValueFromRemainingArguments)][string[]]$Logs,
    [int]$Last = 5,
    [int]$Top = 25
)
$ErrorActionPreference = 'Stop'
$inv = [Globalization.CultureInfo]::InvariantCulture

function Get-Median([double[]]$Values) {
    $sorted = @($Values | Sort-Object)
    $mid = [int][Math]::Floor($sorted.Count / 2)
    if ($sorted.Count % 2) { $sorted[$mid] } else { ($sorted[$mid - 1] + $sorted[$mid]) / 2 }
}

# The names LMB gives the ray-tracing programs (crates\larp-gpu\src\bvh.rs, WALKERS).
$names = @{}
$bvh = Join-Path $PSScriptRoot '..\crates\larp-gpu\src\bvh.rs'
if (Test-Path -LiteralPath $bvh) {
    foreach ($m in [regex]::Matches([IO.File]::ReadAllText($bvh), '\("([0-9a-f]{16})", "(\w+)"\)')) { $names[$m.Groups[1].Value] = $m.Groups[2].Value }
}

$runs = foreach ($log in $Logs) {
    $path = (Resolve-Path -LiteralPath $log).ProviderPath
    $reports = [Collections.Generic.List[hashtable]]::new()
    $stream = [IO.File]::Open($path, 'Open', 'Read', 'ReadWrite')
    $reader = [IO.StreamReader]::new($stream)
    try {
        while ($null -ne ($line = $reader.ReadLine())) {
            if ($line -match 'by command \(timing run\), all \d+ kinds together: ([\d.]+) ms a frame') {
                $reports.Add(@{ '(all commands)' = [double]::Parse($Matches[1], $inv) })
            } elseif ($reports.Count -and $line -match 'by command \(timing run\): ([\d.]+) ms a frame in [\d.]+ commands a frame, the longest [\d.]+ ms: (.+)$') {
                $ms = [double]::Parse($Matches[1], $inv)
                $what = $Matches[2].Trim()
                if ($what -match '\[compute ([0-9a-f]{16})') { $what = $Matches[1] }
                $reports[$reports.Count - 1][$what] += $ms
            }
        }
    } finally { $reader.Dispose() }
    if (-not $reports.Count) { throw "$log has no timing report: was it the diagnostics build with LARP_GPU_TIMING=1 and LARP_D3D12_DRED=1?" }
    $used = @($reports | Select-Object -Last $Last)
    $median = @{}
    foreach ($what in @($used | ForEach-Object { $_.Keys } | Select-Object -Unique)) {
        $median[$what] = Get-Median @($used | ForEach-Object { if ($_.ContainsKey($what)) { $_[$what] } else { 0.0 } })
    }
    [pscustomobject]@{ Name = [IO.Path]::GetFileNameWithoutExtension($path); Reports = $used.Count; Ms = $median }
}
$runs = @($runs)

$rows = foreach ($what in @($runs | ForEach-Object { $_.Ms.Keys } | Select-Object -Unique)) {
    $row = [ordered]@{}
    $times = @($runs | ForEach-Object { if ($_.Ms.ContainsKey($what)) { $_.Ms[$what] } else { 0.0 } })
    for ($i = 0; $i -lt $runs.Count; $i++) { $row["$($i + 1) $($runs[$i].Name)"] = $times[$i].ToString('0.00', $inv) }
    $by = 0.0
    foreach ($t in $times) { if ([Math]::Abs($t - $times[0]) -gt [Math]::Abs($by)) { $by = $t - $times[0] } }
    $row['change'] = $by.ToString('+0.00;-0.00;0.00', $inv)
    $row['program'] = if ($names[$what]) { "$what $($names[$what])" } else { $what.Substring(0, [Math]::Min(70, $what.Length)) }
    $rank = if ($what -eq '(all commands)') { [double]::MaxValue } elseif ($runs.Count -gt 1) { [Math]::Abs($by) } else { $times[0] }
    [pscustomobject]@{ Rank = $rank; Row = [pscustomobject]$row }
}
foreach ($run in $runs) { "$($run.Name): median of $($run.Reports) reports" }
($rows | Sort-Object Rank -Descending | Select-Object -First ($Top + 1)).Row | Format-Table -AutoSize | Out-String -Width 220
