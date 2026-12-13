# Kurulu uygulamanın GERÇEK konumunu bulur. Hiçbir yol varsayılmaz: önce kayıt defteri (NSIS yükleyicisinin yazdığı
# InstallLocation / MainBinaryName), olmazsa beklenen exe adı için bilinen kök dizinlerde disk taraması.
# Saf mantık: kayıt defteri verisi parametre olarak verilir, bu yüzden Windows dışında da test edilebilir.

function ConvertFrom-QuotedPath([string]$Value) {
    if ([string]::IsNullOrWhiteSpace($Value)) { return $null }
    return $Value.Trim().Trim('"').Trim()
}

function Resolve-Install {
    param(
        [object[]]$UninstallEntries = @(),   # DisplayName, InstallLocation, MainBinaryName, UninstallString
        [Parameter(Mandatory)][string]$ProductName,
        [Parameter(Mandatory)][string]$ExpectedExe,
        [string[]]$SearchRoots = @()
    )
    foreach ($e in $UninstallEntries) {
        if ($e.DisplayName -ne $ProductName -and $e.MainBinaryName -ne $ExpectedExe) { continue }
        $dir = ConvertFrom-QuotedPath $e.InstallLocation
        if (-not $dir -and $e.UninstallString) { $dir = Split-Path -Parent (ConvertFrom-QuotedPath $e.UninstallString) }
        if (-not $dir) { continue }
        $exeName = if ($e.MainBinaryName) { $e.MainBinaryName } else { $ExpectedExe }
        return [pscustomobject]@{ Dir = $dir; Exe = (Join-Path $dir $exeName); Uninstaller = (Join-Path $dir 'uninstall.exe'); Source = 'registry' }
    }
    foreach ($root in $SearchRoots) {
        if ([string]::IsNullOrWhiteSpace($root) -or -not (Test-Path -LiteralPath $root)) { continue }
        $hit = Get-ChildItem -LiteralPath $root -Recurse -Depth 3 -Filter $ExpectedExe -File -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($hit) { return [pscustomobject]@{ Dir = $hit.DirectoryName; Exe = $hit.FullName; Uninstaller = (Join-Path $hit.DirectoryName 'uninstall.exe'); Source = 'disk' } }
    }
    return $null
}

# Windows'a özgü: HKCU ve HKLM "Uninstall" anahtarlarındaki kayıtları düz nesnelere çevirir.
function Get-UninstallEntries {
    foreach ($hive in 'HKCU:', 'HKLM:') {
        if (-not (Get-PSDrive -Name $hive.TrimEnd(':') -ErrorAction SilentlyContinue)) { continue }   # kayıt defteri sürücüsü yoksa (Windows dışı) atla
        $base = "$hive\Software\Microsoft\Windows\CurrentVersion\Uninstall"
        if (-not (Test-Path $base)) { continue }
        foreach ($k in Get-ChildItem $base -ErrorAction SilentlyContinue) {
            $p = Get-ItemProperty $k.PSPath -ErrorAction SilentlyContinue
            [pscustomobject]@{ Hive = $hive; Key = $k.PSChildName; DisplayName = $p.DisplayName; InstallLocation = $p.InstallLocation; MainBinaryName = $p.MainBinaryName; UninstallString = $p.UninstallString }
        }
    }
}
