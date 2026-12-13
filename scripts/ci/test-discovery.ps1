# install-discovery.ps1 mantığının testleri (Linux/Windows, PowerShell 7). Kullanım: pwsh scripts/ci/test-discovery.ps1
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/install-discovery.ps1"
$script:fail = 0
function Assert([bool]$cond, [string]$name) { if ($cond) { Write-Host "  ok   $name" } else { Write-Host "  FAIL $name"; $script:fail++ } }

$product = 'TürkiyeCraft Launcher'; $exe = 'tr-launcher.exe'
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("trl-disc-" + [guid]::NewGuid().ToString('N')); New-Item -ItemType Directory -Path $tmp | Out-Null
function Make-Install([string]$dir) { New-Item -ItemType Directory -Force -Path $dir | Out-Null; Set-Content (Join-Path $dir $exe) 'x'; Set-Content (Join-Path $dir 'uninstall.exe') 'x' }

Write-Host 'ConvertFrom-QuotedPath'
Assert ((ConvertFrom-QuotedPath '"C:\a b\c"') -eq 'C:\a b\c') 'tırnaklar kırpılır (NSIS InstallLocation değeri tırnaklı yazılır)'
Assert ($null -eq (ConvertFrom-QuotedPath '  ')) 'boş değer -> null'

Write-Host 'Gerçek senaryo: varsayılan konum %LOCALAPPDATA%\<ürün adı> (Programs YOK) - eski testin kaçırdığı yer'
$local = Join-Path $tmp 'LocalAppData'; $realDir = Join-Path $local $product; Make-Install $realDir
$oldTestWouldSearch = Join-Path $local 'Programs'
Assert (-not (Test-Path $oldTestWouldSearch)) 'eski test yalnızca var olmayan Programs klasörüne bakıyordu'
$entry = [pscustomobject]@{ DisplayName = $product; InstallLocation = "`"$realDir`""; MainBinaryName = $exe; UninstallString = "`"$realDir/uninstall.exe`"" }
$r = Resolve-Install -UninstallEntries @($entry) -ProductName $product -ExpectedExe $exe -SearchRoots @($oldTestWouldSearch)
Assert ($r.Source -eq 'registry') 'kayıt defterinden bulundu'
Assert ($r.Dir -eq $realDir) 'kurulum dizini doğru (boşluk ve Türkçe karakter korunur)'
Assert ((Split-Path -Leaf $r.Exe) -eq $exe -and (Test-Path -LiteralPath $r.Exe)) 'exe adı MainBinaryName kaydından geldi ve dosya var'
Assert (Test-Path -LiteralPath $r.Uninstaller) 'kaldırıcı bulundu'

Write-Host 'Kayıt defteri girdisi yoksa disk taraması (yedek)'
$r2 = Resolve-Install -UninstallEntries @() -ProductName $product -ExpectedExe $exe -SearchRoots @((Join-Path $tmp 'yok'), $local)
Assert ($r2.Source -eq 'disk' -and $r2.Dir -eq $realDir) 'diskte beklenen exe adıyla bulundu'

Write-Host 'Başka uygulamalar ve yanlış adlar'
$other = [pscustomobject]@{ DisplayName = 'Başka Uygulama'; InstallLocation = 'C:\baska'; MainBinaryName = 'baska.exe'; UninstallString = $null }
$r3 = Resolve-Install -UninstallEntries @($other, $entry) -ProductName $product -ExpectedExe $exe
Assert ($r3.Dir -eq $realDir) 'listedeki başka uygulama atlanır'
Assert ($null -eq (Resolve-Install -UninstallEntries @($other) -ProductName $product -ExpectedExe $exe -SearchRoots @((Join-Path $tmp 'bos')))) 'bulunamazsa null (sessizce yanlış yol uydurmaz)'

Write-Host 'InstallLocation boşsa UninstallString kullanılır; MainBinaryName yoksa beklenen ad'
$e4 = [pscustomobject]@{ DisplayName = $product; InstallLocation = $null; MainBinaryName = $null; UninstallString = "`"$realDir/uninstall.exe`"" }
$r4 = Resolve-Install -UninstallEntries @($e4) -ProductName $product -ExpectedExe $exe
Assert ($r4.Dir -eq $realDir -and (Split-Path -Leaf $r4.Exe) -eq $exe) 'dizin kaldırıcı yolundan, exe adı beklenenden'

Write-Host 'Farklı exe adı (mainBinaryName değişirse) kayıttan okunur'
$e5 = [pscustomobject]@{ DisplayName = $product; InstallLocation = $realDir; MainBinaryName = 'Baska Ad.exe'; UninstallString = $null }
Assert ((Split-Path -Leaf (Resolve-Install -UninstallEntries @($e5) -ProductName $product -ExpectedExe $exe).Exe) -eq 'Baska Ad.exe') 'exe adı kayıttan gelir, sabit varsayılmaz'

Remove-Item -Recurse -Force $tmp
if ($script:fail -gt 0) { Write-Host "$($script:fail) test başarısız"; exit 1 }
Write-Host 'Tüm keşif testleri geçti.'
