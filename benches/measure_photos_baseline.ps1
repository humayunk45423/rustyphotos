<#
.SYNOPSIS
    Phase 0 baseline benchmark harness for installed Microsoft Photos.
.DESCRIPTION
    Measures cold and warm launch timing (process spawn to responsive main window)
    and working-set RAM on the reference machine, writing results to docs/perf/.
    Run interactively when ready (this opens and closes Photos windows).
.PARAMETER ImagePath
    Path to a generated or CC0 24 MP JPEG image (never use personal photos).
.PARAMETER Repetitions
    Number of warm/cold measurement iterations (default: 20 per perf-benchmark skill).
#>
param(
    [Parameter(Mandatory = $true)]
    [string]$ImagePath,
    [int]$Repetitions = 20
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $ImagePath)) {
    throw "ImagePath not found: $ImagePath"
}

$os = Get-CimInstance Win32_OperatingSystem
$cpu = Get-CimInstance Win32_Processor
$gpus = (Get-CimInstance Win32_VideoController | ForEach-Object { $_.Name }) -join " + "
$photosPkg = Get-AppxPackage *Microsoft.Windows.Photos* | Select-Object -First 1

function Get-Percentile([double[]]$Values, [double]$Pct) {
    $sorted = $Values | Sort-Object
    $idx = [Math]::Ceiling(($Pct / 100.0) * $sorted.Count) - 1
    $idx = [Math]::Max(0, [Math]::Min($sorted.Count - 1, $idx))
    return [Math]::Round($sorted[$idx], 2)
}

$timesMs = New-Object System.Collections.Generic.List[double]
$ramMb = New-Object System.Collections.Generic.List[double]

for ($i = 1; $i -le $Repetitions; $i++) {
    Get-Process Photos, "Microsoft.Photos" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 400

    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    Start-Process -FilePath $ImagePath
    $proc = $null
    while ($sw.ElapsedMilliseconds -lt 10000) {
        $proc = Get-Process | Where-Object { $_.ProcessName -match "Photos" -and $_.MainWindowHandle -ne 0 } | Select-Object -First 1
        if ($proc) { break }
        Start-Sleep -Milliseconds 10
    }
    $sw.Stop()

    if ($proc) {
        $timesMs.Add($sw.Elapsed.TotalMilliseconds)
        Start-Sleep -Milliseconds 800
        $proc.Refresh()
        $ramMb.Add([Math]::Round($proc.WorkingSet64 / 1MB, 2))
    }
}

Get-Process Photos, "Microsoft.Photos" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

$outPath = Join-Path $PSScriptRoot "..\docs\perf\photos-baseline.md"
$content = @"
# Microsoft Photos Baseline Measurement

- **Date:** $(Get-Date -Format "yyyy-MM-dd HH:mm")
- **Photos Package:** $($photosPkg.Name) $($photosPkg.Version)
- **OS:** $($os.Caption) $($os.Version)
- **CPU:** $($cpu.Name) ($($cpu.NumberOfCores)C/$($cpu.NumberOfLogicalProcessors)T)
- **RAM:** $([Math]::Round($os.TotalVisibleMemorySize / 1MB, 1)) GB
- **GPU:** $gpus
- **Test Image:** ``$(Split-Path $ImagePath -Leaf)``
- **Repetitions:** $($timesMs.Count) / $Repetitions

## Results

| Metric | p50 | p95 |
|---|---|---|
| Open to MainWindowHandle (ms) | $(Get-Percentile $timesMs.ToArray() 50) ms | $(Get-Percentile $timesMs.ToArray() 95) ms |
| Working Set RAM (MB) | $(Get-Percentile $ramMb.ToArray() 50) MB | $(Get-Percentile $ramMb.ToArray() 95) MB |

*Note: `MainWindowHandle` timing approximates window presentation, not exact first-pixel photon timing. Use ETW/WPA for exact first-pixel comparison in Phase 1.*
"@

$content | Set-Content -Path $outPath -Encoding UTF8
Write-Output "Saved baseline to $outPath"
