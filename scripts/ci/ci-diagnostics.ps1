$ErrorActionPreference = 'Continue'

Write-Host "======================================"
Write-Host " TürkiyeCraft Launcher - CI Diagnostics"
Write-Host "======================================"

Write-Host "`n--- Sistem bilgisi ---"
Write-Host "OS: $([System.Environment]::OSVersion.VersionString)"
Write-Host "PowerShell: $($PSVersionTable.PSVersion)"

Write-Host "`n--- GitHub Actions ortamı ---"
Write-Host "Runner OS: $env:RUNNER_OS"
Write-Host "Runner Temp: $env:RUNNER_TEMP"

Write-Host "`n--- Node.js ---"
if (Get-Command node -ErrorAction SilentlyContinue) {
    node --version
} else {
    Write-Warning "Node.js bulunamadı."
}

Write-Host "`n--- npm ---"
if (Get-Command npm -ErrorAction SilentlyContinue) {
    npm --version
} else {
    Write-Warning "npm bulunamadı."
}

Write-Host "`n--- Rust ---"
if (Get-Command rustc -ErrorAction SilentlyContinue) {
    rustc --version
} else {
    Write-Warning "Rust bulunamadı."
}

Write-Host "`n--- Cargo ---"
if (Get-Command cargo -ErrorAction SilentlyContinue) {
    cargo --version
} else {
    Write-Warning "Cargo bulunamadı."
}

Write-Host "`n--- Launcher dosyaları ---"
$paths = @(
    "package.json",
    "package-lock.json",
    "src-tauri/Cargo.toml",
    "src-tauri/tauri.conf.json",
    "src-tauri/target",
    "dist"
)

foreach ($path in $paths) {
    if (Test-Path -LiteralPath $path) {
        Write-Host "[OK] $path"
    } else {
        Write-Host "[YOK] $path"
    }
}

Write-Host "`n--- CI scriptleri ---"
$ciPath = "scripts/ci"

if (Test-Path -LiteralPath $ciPath) {
    Get-ChildItem -LiteralPath $ciPath -File |
        Select-Object Name, Length |
        Format-Table -AutoSize
} else {
    Write-Warning "scripts/ci klasörü bulunamadı."
}

Write-Host "`n--- Tamamlandı ---"
