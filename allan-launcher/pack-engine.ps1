param(
    [Parameter(Mandatory)][string]$PackageRoot,
    [Parameter(Mandatory)][string]$OutDir
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $PackageRoot).Path
$paths = @('bin/larp.exe', 'bin/larp-znver5.exe')
foreach ($path in $paths) {
    $file = Get-Item -LiteralPath (Join-Path $root $path)
    if ($file.PSIsContainer -or $file.Length -lt 2 -or $file.Length -gt 80MB) { throw "Invalid engine: $path" }
    $stream = $file.OpenRead()
    try { if ($stream.ReadByte() -ne 77 -or $stream.ReadByte() -ne 90) { throw "Not a Windows executable: $path" } } finally { $stream.Dispose() }
}
if (!(Test-Path -LiteralPath $OutDir)) { New-Item -ItemType Directory -Path $OutDir | Out-Null }
$out = (Resolve-Path -LiteralPath $OutDir).Path
if ((Get-ChildItem -LiteralPath $out -Force | Measure-Object).Count -ne 0) { throw 'Choose a new, empty output directory.' }
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = Join-Path $out 'allan-lmb-engine-win64.zip'
$archive = [IO.Compression.ZipFile]::Open($zip, [IO.Compression.ZipArchiveMode]::Create)
try {
    foreach ($path in $paths) {
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, (Join-Path $root $path), $path, [IO.Compression.CompressionLevel]::Optimal) | Out-Null
    }
} finally { $archive.Dispose() }
$hash = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
Set-Content -LiteralPath (Join-Path $out 'SHA256SUMS.txt') -Value "$hash  allan-lmb-engine-win64.zip" -Encoding ascii
Write-Host "Created local update assets in $out (nothing published)."
