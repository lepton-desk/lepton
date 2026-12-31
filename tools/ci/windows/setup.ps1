param([Parameter(Mandatory)][string]$Setup, [Parameter(Mandatory)][string]$App, [Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$Msi)
# setup.exe from outside: its window (a screenshot, then closed), `/S` install and what it
# wrote — the folder, Settings → Apps' entry, the Start menu shortcut and its
# AppUserModelID, the link scheme, the notification name — the installed program opened
# and measured, the same version installed again over it, then again and removed while the
# program is open (`/S` leaves it running, `/CLOSE` and the window's Continue close it),
# and what is left. Last, the same app's .msi: setup.exe replaces what it installed, and it
# refuses to install over what setup.exe did. Every check runs; the script fails at the end if any did.
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force $Out | Out-Null
$report = Join-Path $Out "setup.txt"
$failures = [System.Collections.Generic.List[string]]::new()
function Say([string]$line) { Write-Host $line; Add-Content -Path $report -Value $line -Encoding utf8 }
function Check([bool]$ok, [string]$label, [string]$detail) {
  if ($ok) { Say "ok   $label`: $detail" } else { Say "FAIL $label`: $detail"; $failures.Add($label) }
}

$config = Get-Content (Join-Path $App "lepton.config.json") -Raw | ConvertFrom-Json
$product = $config.productName
$identifier = $config.identifier
$version = $config.version
$dir = Join-Path $env:LOCALAPPDATA "Programs\$product"
$uninstallKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$identifier"
$link = Join-Path ([Environment]::GetFolderPath("Programs")) "$product.lnk"
$schemeKey = "HKCU:\Software\Classes\leptonci\shell\open\command"
$aumidKey = "HKCU:\Software\Classes\AppUserModelId\$identifier"
Say "setup.exe: $Setup $((Get-Item $Setup).Length) bytes $((Get-FileHash $Setup).Hash)"

# The window as a user first sees it, then closed as its close button would.
$shown = Start-Process $Setup -PassThru
# Without the handle held, Windows PowerShell loses the exit code.
[void]$shown.Handle
$handle = [System.IntPtr]::Zero
foreach ($i in 1..50) {
  Start-Sleep -Milliseconds 200
  $shown.Refresh()
  if ($shown.MainWindowHandle -ne [System.IntPtr]::Zero) { $handle = $shown.MainWindowHandle; break }
}
Check ($handle -ne [System.IntPtr]::Zero) "window" "the install window opened"
if ($handle -ne [System.IntPtr]::Zero) {
  Start-Sleep -Milliseconds 500
  & (Join-Path $PSScriptRoot "window-facts.ps1") -Id $shown.Id -Handle $handle -Shot (Join-Path $Out "setup-window.png") | ForEach-Object { Say "  $_" }
  [void]$shown.CloseMainWindow()
  Check ($shown.WaitForExit(5000)) "window closes" "exit $($shown.ExitCode)"
  Check ($shown.ExitCode -eq 6) "closing is cancelling" "exit $($shown.ExitCode)"
}
Check (-not (Test-Path $dir)) "nothing before Install" "the window wrote no folder"

$install = Start-Process $Setup -ArgumentList "/S" -Wait -PassThru
Check ($install.ExitCode -eq 0) "install /S" "exit $($install.ExitCode)"
$program = Get-ChildItem (Join-Path $dir "bin") -Filter *.exe -ErrorAction SilentlyContinue | Select-Object -First 1
Check ($null -ne $program) "program" "$($program.FullName)"
Check (Test-Path (Join-Path $dir "uninstall.exe")) "uninstall.exe" "beside bin\ and share\"
Check (Test-Path (Join-Path $dir ".lepton-setup")) ".lepton-setup" "what the folder holds"
Check (-not (Test-Path "$dir.setup-new") -and -not (Test-Path "$dir.setup-old")) "no staging left" "$dir.setup-new, .setup-old"

$entry = Get-ItemProperty $uninstallKey -ErrorAction SilentlyContinue
Check ($null -ne $entry) "Settings → Apps" $uninstallKey
if ($entry) {
  Check ($entry.DisplayName -eq $product) "DisplayName" $entry.DisplayName
  Check ($entry.DisplayVersion -eq $version) "DisplayVersion" $entry.DisplayVersion
  Check ($entry.InstallLocation -eq $dir) "InstallLocation" $entry.InstallLocation
  Check ($entry.UninstallString -eq "`"$dir\uninstall.exe`"") "UninstallString" $entry.UninstallString
  Say "     EstimatedSize $($entry.EstimatedSize) KB, Publisher $($entry.Publisher), DisplayIcon $($entry.DisplayIcon)"
}

Check (Test-Path $link) "shortcut" $link
if (Test-Path $link) {
  $shell = New-Object -ComObject Shell.Application
  $item = $shell.NameSpace((Split-Path $link)).ParseName((Split-Path $link -Leaf))
  $aumid = $item.ExtendedProperty("System.AppUserModel.ID")
  Check ($aumid -eq $identifier) "shortcut AppUserModelID" "$aumid"
  $target = (New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath
  Check ($target -eq $program.FullName) "shortcut target" $target
}
$command = (Get-ItemProperty $schemeKey -ErrorAction SilentlyContinue).'(default)'
Check ($command -eq "`"$($program.FullName)`" `"%1`"") "leptonci: scheme" "$command"
$name = (Get-ItemProperty $aumidKey -ErrorAction SilentlyContinue).DisplayName
Check ($name -eq $product) "notification name" "$name"

if ($program) {
  & (Join-Path $PSScriptRoot "measure.ps1") -Exe $program.FullName -Out (Join-Path $Out "installed")
  Check ($LASTEXITCODE -eq 0) "installed program" "measure.ps1 exit $LASTEXITCODE"
}

# The same version again: set aside and replaced whole, as an update is.
$again = Start-Process $Setup -ArgumentList "/S" -Wait -PassThru
Check ($again.ExitCode -eq 0) "install again /S" "exit $($again.ExitCode)"
Check (Test-Path (Join-Path $dir "uninstall.exe")) "after reinstall" "uninstall.exe is there"

# With the program open: `/S` says so and changes nothing, the window asks first, `/CLOSE`
# closes it. Closed as its own close button would, its exit code is 0; ended by force, not.
. (Join-Path $PSScriptRoot "input.ps1")
function WaitFor([scriptblock]$ready, [int]$seconds) {
  for ($i = 0; $i -lt $seconds * 5; $i++) { if (& $ready) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
function OpenProgram {
  $opened = Start-Process $program.FullName -PassThru
  [void]$opened.Handle
  Check (WaitFor { (AppWindow $opened.Id) -ne [System.IntPtr]::Zero } 30) "program open" "process $($opened.Id)"
  # Its page too: WebView2's processes hold the folder as they do for a user.
  Start-Sleep -Seconds 3
  return $opened
}
function Listing { return (Get-ChildItem $dir -Recurse -Force -File | ForEach-Object { "$($_.FullName) $($_.Length)" }) -join "`n" }
if ($program) {
  $running = OpenProgram
  $before = Listing
  $busy = Start-Process $Setup -ArgumentList "/S" -Wait -PassThru
  Check ($busy.ExitCode -eq 4) "install /S while open" "exit $($busy.ExitCode)"
  Check (-not $running.HasExited -and (Listing) -eq $before) "left alone" "the program runs, its folder as it was"
  $busy = Start-Process (Join-Path $dir "uninstall.exe") -ArgumentList "/S" -Wait -PassThru
  Check ($busy.ExitCode -eq 4) "uninstall /S while open" "exit $($busy.ExitCode)"
  Check (-not $running.HasExited -and (Listing) -eq $before) "left whole" "the program runs, no file removed"

  $asks = Start-Process $Setup -PassThru
  [void]$asks.Handle
  $WM_COMMAND = 0x111
  Check (WaitFor { [W.I]::WindowOf([uint32]$asks.Id, "LeptonSetup") -ne [System.IntPtr]::Zero } 10) "window while open" "opened"
  $window = [W.I]::WindowOf([uint32]$asks.Id, "LeptonSetup")
  [void][W.I]::SendMessageW($window, $WM_COMMAND, [System.IntPtr]1, [System.IntPtr]::Zero)
  Start-Sleep -Seconds 3
  Check (-not $running.HasExited) "asks before closing" "the program runs until Continue"
  & (Join-Path $PSScriptRoot "window-facts.ps1") -Id $asks.Id -Handle $window -Shot (Join-Path $Out "setup-asks.png") | ForEach-Object { Say "  $_" }
  [void][W.I]::SendMessageW($window, $WM_COMMAND, [System.IntPtr]1, [System.IntPtr]::Zero)
  Check ($running.WaitForExit(40000) -and $running.ExitCode -eq 0) "Continue closes it" "exit $($running.ExitCode)"
  Start-Sleep -Seconds 5
  & (Join-Path $PSScriptRoot "window-facts.ps1") -Id $asks.Id -Handle $window -Shot (Join-Path $Out "setup-closed-it.png") | Out-Null
  [void]$asks.CloseMainWindow()
  Check ($asks.WaitForExit(5000) -and $asks.ExitCode -eq 0) "installed after Continue" "exit $($asks.ExitCode)"

  $running = OpenProgram
  $closing = Start-Process $Setup -ArgumentList "/S", "/CLOSE" -Wait -PassThru
  Check ($closing.ExitCode -eq 0) "install /S /CLOSE" "exit $($closing.ExitCode)"
  Check ($running.WaitForExit(1000) -and $running.ExitCode -eq 0) "closed by /CLOSE" "exit $($running.ExitCode)"
  Check (-not (Test-Path "$dir.setup-new") -and -not (Test-Path "$dir.setup-old")) "no staging left after /CLOSE" "$dir.setup-new, .setup-old"
  # For the uninstall below, which closes it.
  $running = OpenProgram
}

# The uninstall window, then closed; then `/S /CLOSE`.
$asking = Start-Process (Join-Path $dir "uninstall.exe") -PassThru
foreach ($i in 1..50) {
  Start-Sleep -Milliseconds 200
  $asking.Refresh()
  if ($asking.MainWindowHandle -ne [System.IntPtr]::Zero) { break }
}
if ($asking.MainWindowHandle -ne [System.IntPtr]::Zero) {
  Start-Sleep -Milliseconds 500
  & (Join-Path $PSScriptRoot "window-facts.ps1") -Id $asking.Id -Handle $asking.MainWindowHandle -Shot (Join-Path $Out "uninstall-window.png") | ForEach-Object { Say "  $_" }
  [void]$asking.CloseMainWindow()
  [void]$asking.WaitForExit(5000)
}
Check ($asking.HasExited -and (Test-Path $dir)) "uninstall window" "opened and closed, nothing removed"

$remove = Start-Process (Join-Path $dir "uninstall.exe") -ArgumentList "/S", "/CLOSE" -Wait -PassThru
Check ($remove.ExitCode -eq 0) "uninstall /S /CLOSE" "exit $($remove.ExitCode)"
$left = if (Test-Path $dir) { (Get-ChildItem $dir -Recurse -Force | ForEach-Object { $_.FullName }) -join ", " } else { "" }
Check (-not (Test-Path $dir)) "folder removed" "$left"
Check (-not (Test-Path $uninstallKey)) "entry removed" $uninstallKey
Check (-not (Test-Path $link)) "shortcut removed" $link
Check (-not (Test-Path "HKCU:\Software\Classes\leptonci")) "scheme removed" "leptonci"
Check (-not (Test-Path $aumidKey)) "notification name removed" $aumidKey
$moved = Get-ChildItem $env:TEMP -Filter "lepton-uninstall-*.exe" -ErrorAction SilentlyContinue
Say "     uninstall.exe moved to the temporary folder: $(($moved | ForEach-Object { $_.Name }) -join ', ')"
$data = @((Join-Path $env:LOCALAPPDATA $identifier), (Join-Path $env:APPDATA $identifier)) | Where-Object { Test-Path $_ }
Say "     the app's data kept: $($data -join ', ')"

# One application, two packages, one folder: never both installed.
function Msiexec([string]$what, [string]$log) {
  return (Start-Process msiexec -ArgumentList "$what `"$Msi`" /qn /l*v `"$(Join-Path $Out $log)`"" -Wait -PassThru).ExitCode
}
# The app's products as Windows Installer lists them. Not its keys under Uninstall: none was
# found under this user's with the MSI installed (run 53049253295).
function MsiEntries {
  $installer = New-Object -ComObject WindowsInstaller.Installer
  return @($installer.ProductsEx("", "", 7) | Where-Object { try { $_.InstallProperty("ProductName") -eq $product } catch { $false } }).Count
}
function Remains { return @($dir, $link, $uninstallKey, $schemeKey, $aumidKey) | Where-Object { Test-Path $_ } }

$code = Msiexec "/i" "msi-first.log"
Check ($code -eq 0 -and (MsiEntries) -eq 1) "msi first" "exit $code"
$running = OpenProgram
$before = Listing
$busy = Start-Process $Setup -ArgumentList "/S" -Wait -PassThru
Check ($busy.ExitCode -eq 4) "setup /S while the msi's program is open" "exit $($busy.ExitCode)"
Check (-not $running.HasExited -and (Listing) -eq $before -and (MsiEntries) -eq 1) "msi left alone" "its files and entry as they were"

$asks = Start-Process $Setup -PassThru
[void]$asks.Handle
if (WaitFor { [W.I]::WindowOf([uint32]$asks.Id, "LeptonSetup") -ne [System.IntPtr]::Zero } 10) {
  $window = [W.I]::WindowOf([uint32]$asks.Id, "LeptonSetup")
  Start-Sleep -Milliseconds 500
  & (Join-Path $PSScriptRoot "window-facts.ps1") -Id $asks.Id -Handle $window -Shot (Join-Path $Out "setup-over-msi.png") | Out-Null
}
[void]$asks.CloseMainWindow()
Check ($asks.WaitForExit(5000) -and $asks.ExitCode -eq 6 -and (MsiEntries) -eq 1) "window over the msi" "exit $($asks.ExitCode), nothing changed"

$over = Start-Process $Setup -ArgumentList "/S", "/CLOSE" -Wait -PassThru
Check ($over.ExitCode -eq 0) "setup replaces the msi" "exit $($over.ExitCode)"
Check ($running.WaitForExit(1000) -and $running.ExitCode -eq 0) "msi's program closed" "exit $($running.ExitCode)"
Check ((MsiEntries) -eq 0) "one entry left" "Windows Installer has $(MsiEntries)"
Check ((@(Remains).Count -eq 5) -and (Test-Path (Join-Path $dir ".lepton-setup"))) "setup's own in place" "$(Remains)"
Check (-not (Test-Path "$dir.setup-new") -and -not (Test-Path "$dir.setup-old")) "no staging left over the msi" "$dir.setup-new, .setup-old"

$before = Listing
$code = Msiexec "/i" "msi-refused.log"
Check ($code -eq 1603) "msi over setup is refused" "exit $code"
Check ((Listing) -eq $before -and (MsiEntries) -eq 0 -and @(Remains).Count -eq 5) "setup left alone" "its files and entry as they were"

$remove = Start-Process (Join-Path $dir "uninstall.exe") -ArgumentList "/S" -Wait -PassThru
Check ($remove.ExitCode -eq 0 -and @(Remains).Count -eq 0) "uninstalled after the msi" "exit $($remove.ExitCode) $(Remains)"
$code = Msiexec "/i" "msi-after.log"
Check ($code -eq 0) "msi after setup is gone" "exit $code"
$code = Msiexec "/x" "msi-removed.log"
Check ($code -eq 0 -and @(Remains).Count -eq 0) "msi removed" "exit $code $(Remains)"

if ($failures.Count) { Say "failed: $($failures -join ', ')"; exit 1 }
Say "all passed"
