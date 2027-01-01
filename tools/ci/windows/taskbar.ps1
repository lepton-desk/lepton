# The app's taskbar button for measure.ps1 (dot-sourced, after input.ps1): what the page
# asked `setTaskbar` for, read from the screen. The taskbar belongs to Explorer, so there
# is no value to ask for; the core's badge is found by its own red (taskbar.zig), and a
# progress by what changes around it. Every state leaves a screenshot.
Add-Type -Name T -Namespace W -MemberDefinition @'
// Pixels (BGRA) within 8 of the badge's #C42B1C: how many, and the middle of them (x).
public static int[] Badge(byte[] p, int width) {
  int count = 0; long sum = 0;
  for (int i = 0; i + 3 < p.Length; i += 4) {
    if (System.Math.Abs(p[i + 2] - 0xC4) > 8 || System.Math.Abs(p[i + 1] - 0x2B) > 8 || System.Math.Abs(p[i] - 0x1C) > 8) continue;
    count++; sum += (i / 4) % width;
  }
  return new int[] { count, count == 0 ? -1 : (int)(sum / count) };
}
// Pixels that differ by more than 24 in a channel, between the columns `from` and `to`.
public static int Changed(byte[] a, byte[] b, int width, int from, int to) {
  int count = 0;
  for (int i = 0; i + 3 < a.Length && i + 3 < b.Length; i += 4) {
    int x = (i / 4) % width;
    if (x < from || x > to) continue;
    if (System.Math.Abs(a[i] - b[i]) > 24 || System.Math.Abs(a[i + 1] - b[i + 1]) > 24 || System.Math.Abs(a[i + 2] - b[i + 2]) > 24) count++;
  }
  return count;
}
'@
Add-Type -AssemblyName System.Drawing

# The taskbar as it is on screen now: its pixels, its width, and a picture of it.
function TaskbarPixels([string]$shot) {
  $bar = [W.I]::FindWindowW("Shell_TrayWnd", $null)
  if ($bar -eq [System.IntPtr]::Zero) { return $null }
  $r = WindowRect $bar
  $width = $r.Right - $r.Left; $height = $r.Bottom - $r.Top
  if ($width -le 0 -or $height -le 0) { return $null }
  $bmp = New-Object System.Drawing.Bitmap $width, $height, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($r.Left, $r.Top, 0, 0, $bmp.Size)
  $bmp.Save($shot, [System.Drawing.Imaging.ImageFormat]::Png)
  $all = New-Object System.Drawing.Rectangle 0, 0, $width, $height
  $data = $bmp.LockBits($all, [System.Drawing.Imaging.ImageLockMode]::ReadOnly, $bmp.PixelFormat)
  $bytes = New-Object byte[] ($data.Stride * $height)
  [System.Runtime.InteropServices.Marshal]::Copy($data.Scan0, $bytes, 0, $bytes.Length)
  $bmp.UnlockBits($data); $g.Dispose(); $bmp.Dispose()
  return @{ Bytes = $bytes; Width = $width; Height = $height }
}
