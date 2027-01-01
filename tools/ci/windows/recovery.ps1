# The page's processes ended from outside, for measure.ps1 (dot-sourced): the window must
# come back with what the page had entrusted to the core (`keep`, ci-page.ts). WebView2's
# browser process is the app's own child, its page processes (`--type=renderer`) that one's.
function EngineProcess { return @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe' AND ParentProcessId=$($app.Id)") }
function PageProcesses {
  foreach ($engine in EngineProcess) {
    Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe' AND ParentProcessId=$($engine.ProcessId)" |
      Where-Object { $_.CommandLine -match "--type=renderer" }
  }
}
function End([object[]]$processes) {
  foreach ($one in $processes) { Stop-Process -Id $one.ProcessId -Force -ErrorAction SilentlyContinue }
}
function Keep([string]$word) {
  Hand "leptonci://keep/$word"
  if (Until { (Title) -eq "ci keep $word" } 15) { return $true }
  Fail "keep $word" "title '$(Title)'"
  return $false
}
# A small window of this script's own in the bottom right corner, brought to the front by a
# click on it, as a user would. Not the desktop: Windows refused that one (CI), the window
# stayed in front and the check passed without having checked anything.
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$script:other = $null
function CloseOther { if ($script:other) { $script:other.Close(); $script:other = $null; [System.Windows.Forms.Application]::DoEvents() } }
function Behind {
  CloseOther
  $form = New-Object System.Windows.Forms.Form
  $form.Text = "another window"; $form.TopMost = $true; $form.ShowInTaskbar = $false
  $form.StartPosition = [System.Windows.Forms.FormStartPosition]::Manual
  $area = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
  $form.Bounds = New-Object System.Drawing.Rectangle ($area.Right - 220), ($area.Bottom - 160), 200, 140
  $form.Show(); $script:other = $form
  [System.Windows.Forms.Application]::DoEvents()
  Click ($form.Left + 100) ($form.Top + 90)
  $front = Until { [System.Windows.Forms.Application]::DoEvents(); [W.I]::GetForegroundWindow() -eq $form.Handle } 5
  if (-not $front) { Fail "behind another window" (Keyboard (Handle)) }
}
# The window comes to the front again and a key reaches its page.
function KeyReaches([string]$when) {
  Front (Handle); CloseOther; Key $VK_K
  if (Until { (Title) -eq "ci key k" } 5) { Say "ok   ${when}: a key reached the page" } else { Fail "key, $when" "title '$(Title)'; $(Keyboard (Handle))" }
}
function Recovery {
  Behind; KeyReaches "brought to the front"
  if (-not (Keep "page")) { return }
  Behind
  $ended = @(PageProcesses)
  if (-not $ended.Count) { Fail "recovery" "no page process found"; return }
  End $ended
  if (Until { (Title) -eq "ci kept page" } 20) { Say "ok   the page's process ended: opened again with what it kept" } else { Fail "page process ended" "title '$(Title)'"; return }
  [void](Facts "after-page-process")
  KeyReaches "the page ended behind another window"

  if (-not (Keep "engine")) { return }
  End (EngineProcess)
  if (Until { (Title) -eq "ci kept engine" } 45) { Say "ok   the engine's process ended: a new one in the same window, with what was kept" } else { Fail "engine process ended" "title '$(Title)'"; return }
  [void](Facts "after-engine-process")
  KeyReaches "the engine ended"

  # Again and again: the third or so within a minute stops it, and the window says so.
  if (-not (Keep "often")) { return }
  $stopped = $false
  for ($i = 1; $i -le 5 -and -not $stopped; $i++) {
    Behind
    End @(PageProcesses)
    [void](Until { (Title) -ne "ci keep often" } 20)
    # A page opened again names itself `ci kept`; the stopped one has no title of its own.
    $stopped = (Until { -not (Title).StartsWith("ci ") } 3)
    if (-not $stopped -and -not (Keep "often")) { return }
  }
  Start-Sleep -Seconds 1
  [void](Facts "stopped")
  if ($stopped) { Say "ok   ended $i times more: the window says so instead (stopped.png)" } else { Fail "stopped page" "title '$(Title)'"; return }
  # Its link has the focus.
  Say "before Front: $(Keyboard (Handle))"
  Front (Handle); CloseOther
  Say "before Enter: $(Keyboard (Handle))"
  Key $VK_RETURN
  if (Until { (Title) -eq "ci kept often" } 10) { Say "ok   Enter on Try again opened the page, with what it kept"; return }
  Fail "try again" "title '$(Title)'; $(Keyboard (Handle))"
  [void](Facts "after-enter")
  # Is it the keyboard or the link? A click on the link, where stopped.png shows it.
  $origin = ClientOrigin (Handle); $size = ClientSize (Handle)
  Click ($origin.X + [int]($size.Right / 2) - 135) ($origin.Y + [int]($size.Bottom / 2) + 20)
  if (Until { (Title) -eq "ci kept often" } 10) { Say "     a click on it does open the page: the keyboard is what fails" } else { Say "     a click on it does not either: title '$(Title)'" }
}
