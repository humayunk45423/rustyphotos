param(
    [ValidateSet("check", "fast", "release", "installer")]
    [string]$Mode = "fast",
    [switch]$Gpu
)

$ErrorActionPreference = "Stop"

# Keep a single warm cache on D:\ (never deleted between runs).
$env:CARGO_TARGET_DIR = "D:\rustyphotos-build"
$env:CARGO_BUILD_JOBS = "16"

$mingw = "C:\Users\Humayoun\AppData\Local\Microsoft\WinGet\Packages\BrechtSanders.WinLibs.POSIX.UCRT_Microsoft.Winget.Source_8wekyb3d8bbwe\mingw64\bin"
if (Test-Path $mingw) {
    $env:PATH = "$mingw;$env:PATH"
}

$features = @()
if ($Gpu) {
    $features = @("--features", "gpu")
}

switch ($Mode) {
    "check" {
        cargo +1.98.1-x86_64-pc-windows-gnu fmt --all -- --check
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        cargo +1.98.1-x86_64-pc-windows-gnu clippy --workspace --all-targets -- -D warnings
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        cargo +1.98.1-x86_64-pc-windows-gnu test --workspace
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }
    "fast" {
        cargo +1.98.1-x86_64-pc-windows-gnu build -p rustyphotos-app --profile fast-release @features
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        Write-Host "Built: D:\rustyphotos-build\fast-release\rustyphotos.exe" -ForegroundColor Green
    }
    "release" {
        cargo +1.98.1-x86_64-pc-windows-gnu build -p rustyphotos-app --release @features
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        Write-Host "Built: D:\rustyphotos-build\release\rustyphotos.exe" -ForegroundColor Green
    }
    "installer" {
        cargo +1.98.1-x86_64-pc-windows-gnu build -p rustyphotos-app --release @features
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        New-Item -ItemType Directory -Force -Path "dist" | Out-Null
        Copy-Item -Force "D:\rustyphotos-build\release\rustyphotos.exe" "dist\rustyphotos.exe"
        $iscc = "C:\Users\Humayoun\AppData\Local\Programs\Inno Setup 6\ISCC.exe"
        & $iscc "packaging\rustyphotos.iss"
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        $ver = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
        $installer = "RustyPhotos-Setup-$ver-x64.exe"
        $h1 = (Get-FileHash "dist\rustyphotos.exe" -Algorithm SHA256).Hash.ToLower()
        $h2 = (Get-FileHash "dist\$installer" -Algorithm SHA256).Hash.ToLower()
        Set-Content -Path "dist\SHA256SUMS.txt" -Value ("$h1 *rustyphotos.exe`n$h2 *$installer")
        Get-Content "dist\SHA256SUMS.txt"
    }
}
