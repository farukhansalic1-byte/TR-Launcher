# Windows temiz kurulum testi (GitHub Actions, PowerShell 7). Üç aşama; durum bir JSON dosyasıyla taşınır.
#   Install   : NSIS sessiz kurulum -> GERÇEK kurulum konumu ve exe adı kayıt defterinden bulunur
#   Launch    : kurulan exe çalıştırılır; uygulamanın WebView2 arayüzünün gerçekten ayağa kalktığı doğrulanır
#   Uninstall : sessiz kaldırma bitene kadar beklenir; uygulama silinmiş, kullanıcı verisi korunmuş olmalı
param(
    [Parameter(Mandatory)][ValidateSet('Install', 'Launch', 'Uninstall')][string]$Phase,
    [string]$SetupExe,
    [string]$ConfPath = 'src-tauri/tauri.conf.json',
    [string]$ExpectedExe = 'tr-launcher.exe',   # Cargo paket adı; tauri.conf.json'da mainBinaryName tanımlı değil
    [string]$StatePath = (Join-Path ($env:RUNNER_TEMP ?? [IO.Path]::GetTempPath()) 'trl-install-state.json')
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/install-discovery.ps1"

$conf = Get-Content -Raw -Encoding UTF8 $ConfPath | ConvertFrom-Json
$product = $conf.productName
$ident = $conf.identifier
# Kaldırmanın dokunmaması gereken kullanıcı verileri: launcher verisi + Tauri/WebView2 verisi (ayarlar, profiller)
$sentinels = @(
    (Join-Path (Join-Path $env:APPDATA 'TurkiyeCraftLauncher') 'kontrol.txt'),
    (Join-Path (Join-Path $env:APPDATA $ident) 'kontrol.txt'),
    (Join-Path (Join-Path $env:LOCALAPPDATA $ident) 'kontrol.txt')
)
function ProductEntries { Get-UninstallEntries | Where-Object { $_.DisplayName -eq $product -or $_.MainBinaryName -eq $ExpectedExe } }

function Show-InstallDiagnostics {
    Write-Host '--- TANI: kurulum sonrası durum ---'
    Write-Host "Aranan ürün: '$product', exe: '$ExpectedExe'"
    Write-Host 'Uninstall kayıtları (adında Craft geçenler):'
    Get-UninstallEntries | Where-Object { $_.DisplayName -like '*Craft*' -or $_.MainBinaryName -like '*launcher*' } | Format-List | Out-String | Write-Host
    foreach ($r in @($env:LOCALAPPDATA, $env:ProgramFiles, ${env:ProgramFiles(x86)})) {
        if (-not $r -or -not (Test-Path -LiteralPath $r)) { continue }
        Write-Host "[$r] alt klasörleri (Craft/launcher içerenler):"
        Get-ChildItem -LiteralPath $r -Directory -ErrorAction SilentlyContinue | Where-Object { $_.Name -like '*Craft*' -or $_.Name -like '*launcher*' } | ForEach-Object {
            Write-Host "  $($_.FullName)"
            Get-ChildItem -LiteralPath $_.FullName -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "      $($_.Name)" }
        }
    }
}

switch ($Phase) {
    'Install' {
        if (-not $SetupExe -or -not (Test-Path -LiteralPath $SetupExe)) { throw "Kurulum dosyası bulunamadı: '$SetupExe'" }
        Write-Host "Kurulum dosyası: $SetupExe ($([math]::Round((Get-Item -LiteralPath $SetupExe).Length / 1MB, 1)) MB)"
        $already = @(ProductEntries)
        if ($already.Count -gt 0) { throw "Temiz kurulum testi için ortam temiz değil; uygulama zaten kayıtlı: $($already[0].InstallLocation)" }
        foreach ($s in $sentinels) { New-Item -ItemType Directory -Force -Path (Split-Path -Parent $s) | Out-Null; 'kullanici verisi' | Set-Content -Path $s }
        Write-Host "Kullanıcı verisi işaret dosyaları oluşturuldu ($($sentinels.Count) konum)."

        $p = Start-Process -FilePath $SetupExe -ArgumentList '/S' -Wait -PassThru
        Write-Host "Yükleyici çıkış kodu: $($p.ExitCode)"
        if ($p.ExitCode -ne 0) { Show-InstallDiagnostics; throw "Yükleyici sıfırdan farklı kodla çıktı: $($p.ExitCode)" }

        $roots = @($env:LOCALAPPDATA, $env:ProgramFiles, ${env:ProgramFiles(x86)})
        $found = Resolve-Install -UninstallEntries @(Get-UninstallEntries) -ProductName $product -ExpectedExe $ExpectedExe -SearchRoots $roots
        if (-not $found) { Show-InstallDiagnostics; throw 'Kurulum sonrası uygulama ne kayıt defterinde ne de bilinen klasörlerde bulundu.' }
        if (-not (Test-Path -LiteralPath $found.Exe)) { Show-InstallDiagnostics; throw "Kayıtta görünen exe diskte yok: $($found.Exe)" }
        if (-not (Test-Path -LiteralPath $found.Uninstaller)) { Show-InstallDiagnostics; throw "Kaldırıcı bulunamadı: $($found.Uninstaller)" }
        $size = [math]::Round((Get-Item -LiteralPath $found.Exe).Length / 1MB, 1)
        Write-Host "GERÇEK kurulum konumu : $($found.Dir)   (bulunma yolu: $($found.Source))"
        Write-Host "GERÇEK exe dosyası    : $(Split-Path -Leaf $found.Exe)  ($size MB)"
        Write-Host "Kaldırıcı             : $($found.Uninstaller)"
        $default = Join-Path $env:LOCALAPPDATA $product
        Write-Host "Varsayılan konumla (%LOCALAPPDATA%\<ürün adı>) aynı mı: $($found.Dir -eq $default)"
        if ($found.Source -ne 'registry') { Write-Host '::warning::Kurulum kayıt defterinde görünmüyor; yalnızca disk taramasıyla bulundu.' }
        [pscustomobject]@{ dir = $found.Dir; exe = $found.Exe; uninstaller = $found.Uninstaller; source = $found.Source } | ConvertTo-Json | Set-Content -Path $StatePath -Encoding UTF8
        Write-Host "Durum yazıldı: $StatePath"
    }

    'Launch' {
        $st = Get-Content -Raw -Encoding UTF8 $StatePath | ConvertFrom-Json
        Write-Host "Uygulama başlatılıyor: $($st.exe)"
        $proc = Start-Process -FilePath $st.exe -PassThru
        $deadline = (Get-Date).AddSeconds(45); $okSince = $null; $verified = $false
        while ((Get-Date) -lt $deadline) {
            Start-Sleep -Seconds 1
            $proc.Refresh()
            if ($proc.HasExited) { throw "Uygulama başladıktan sonra kendiliğinden kapandı (çıkış kodu: $($proc.ExitCode))." }
            # Uygulamanın WebView2 süreci kendi kimliğini (identifier) kullanıcı verisi klasöründe taşır: arayüz gerçekten kuruldu demektir.
            $wv = @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" -ErrorAction SilentlyContinue | Where-Object { $_.CommandLine -like "*$ident*" })
            if ($wv.Count -gt 0) {
                if (-not $okSince) { $okSince = Get-Date } elseif (((Get-Date) - $okSince).TotalSeconds -ge 5) { $verified = $true; break }
            } else { $okSince = $null }
        }
        if (-not $verified) {
            $proc.Refresh()
            Write-Host "Uygulama süreci canlı mı: $(-not $proc.HasExited); pencere başlığı: '$($proc.MainWindowTitle)'"
            Write-Host 'Çalışan msedgewebview2 süreçleri:'
            Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "  pid $($_.ProcessId): $(($_.CommandLine -replace '\s+', ' ').Substring(0, [math]::Min(160, $_.CommandLine.Length)))" }
            if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force }
            throw 'Uygulama çalışıyor ama WebView2 arayüzü 45 saniyede ayağa kalkmadı (WebView2 eksik olabilir).'
        }
        $proc.Refresh()
        Write-Host "Uygulama AÇILDI: pid $($proc.Id), pencere başlığı '$($proc.MainWindowTitle)', WebView2 süreç sayısı: $($wv.Count)"
        Stop-Process -Id $proc.Id -Force
        Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" -ErrorAction SilentlyContinue | Where-Object { $_.CommandLine -like "*$ident*" } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
        Start-Sleep -Seconds 2
    }

    'Uninstall' {
        $st = Get-Content -Raw -Encoding UTF8 $StatePath | ConvertFrom-Json
        if (-not (Test-Path -LiteralPath $st.uninstaller)) { throw "Kaldırıcı yok: $($st.uninstaller)" }
        # /DELETEAPPDATA verilmez: varsayılan kaldırma kullanıcı verisine dokunmamalı.
        $p = Start-Process -FilePath $st.uninstaller -ArgumentList '/S' -Wait -PassThru
        Write-Host "Kaldırıcı çıkış kodu: $($p.ExitCode)"
        # NSIS kaldırıcısı kendini geçici klasöre kopyalayıp hemen dönebilir; bu yüzden bitişi sonuçtan doğrularız.
        $deadline = (Get-Date).AddSeconds(120)
        do {
            Start-Sleep -Seconds 2
            $exeGone = -not (Test-Path -LiteralPath $st.exe)
            $regGone = @(ProductEntries).Count -eq 0
        } until (($exeGone -and $regGone) -or (Get-Date) -gt $deadline)
        if (-not ($exeGone -and $regGone)) { throw "Kaldırma 120 saniyede tamamlanmadı (exe silindi: $exeGone, kayıt silindi: $regGone)." }
        Write-Host 'Kaldırma tamamlandı: exe silindi ve kayıt defteri girdisi kaldırıldı.'
        foreach ($s in $sentinels) {
            if (-not (Test-Path -LiteralPath $s)) { throw "Kaldırma kullanıcı verisini sildi: $s" }
            Write-Host "  korundu: $s"
            Remove-Item -LiteralPath $s -Force   # yalnızca testin kendi oluşturduğu işaret dosyası temizlenir
        }
        Write-Host 'Kullanıcı verisi korundu (varsayılan kaldırma veriyi silmez).'
    }
}
