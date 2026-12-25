# Starts the app at several display scales and looks at it from Windows' side:
# is it drawn at the screen's own resolution, does Windows know its maximise
# button, and does the Winamp player keep its size whatever Windows or another
# program does to it? Writes close-ups to $Out and to the log (as base64, since
# the artifact host isn't always reachable).
param(
  [Parameter(Mandatory = $true)] [string] $Exe,
  [string] $Out = 'smoke',
  [int[]] $Scales = @(100, 125, 150)
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class Desk {
    public delegate bool EnumProc(IntPtr hwnd, IntPtr lParam);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr lParam);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool IsZoomed(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool ShowWindowAsync(IntPtr hwnd, int cmd);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out RECT r);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hwnd, out RECT r);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hwnd, ref POINT p);
    [DllImport("user32.dll", EntryPoint = "GetWindowLongPtrW")] static extern IntPtr GetWindowLongPtr(IntPtr hwnd, int index);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
    [DllImport("user32.dll")] static extern IntPtr GetWindowDpiAwarenessContext(IntPtr h);
    [DllImport("user32.dll")] static extern bool AreDpiAwarenessContextsEqual(IntPtr a, IntPtr b);
    [DllImport("user32.dll")] static extern int GetAwarenessFromDpiAwarenessContext(IntPtr c);
    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr h);
    [DllImport("shcore.dll")] static extern int GetDpiForMonitor(IntPtr m, int type, out uint x, out uint y);
    [DllImport("user32.dll")] static extern IntPtr MonitorFromPoint(POINT p, uint f);
    [DllImport("user32.dll", SetLastError = true)] static extern bool SystemParametersInfo(uint a, int p, IntPtr v, uint f);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint f);
    [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
    [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint f, UIntPtr e);
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr hwnd);
    [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr hwnd, IntPtr dc);
    [DllImport("gdi32.dll")] static extern bool BitBlt(IntPtr dst, int x, int y, int w, int h, IntPtr src, int sx, int sy, uint rop);

    // Everything here is in the screen's own pixels.
    static void Physical() { SetThreadDpiAwarenessContext(new IntPtr(-4)); }

    public static uint ScreenDpi() {
        Physical(); uint x, y; POINT o = new POINT();
        GetDpiForMonitor(MonitorFromPoint(o, 1), 0, out x, out y); return x;
    }
    // Steps above or below the scale Windows recommends for this screen (what Settings > Display > Scale does).
    public static bool SetScale(int steps) { return SystemParametersInfo(0x009F, steps, IntPtr.Zero, 1); }

    public static IntPtr MainWindow(uint pid) {
        IntPtr found = IntPtr.Zero;
        EnumWindows(delegate(IntPtr h, IntPtr l) {
            uint p; GetWindowThreadProcessId(h, out p);
            StringBuilder s = new StringBuilder(64); GetWindowText(h, s, 64);
            if (p == pid && IsWindowVisible(h) && s.ToString() == "Spotidwid") found = h;
            return true;
        }, IntPtr.Zero);
        return found;
    }
    public static RECT Rect(IntPtr h) { Physical(); RECT r; GetWindowRect(h, out r); return r; }
    public static RECT Client(IntPtr h) {
        Physical(); RECT r; GetClientRect(h, out r); POINT p = new POINT(); ClientToScreen(h, ref p);
        r.Left += p.X; r.Right += p.X; r.Top += p.Y; r.Bottom += p.Y; return r;
    }
    public static string Describe(IntPtr h) {
        RECT w = Rect(h), c = Client(h); IntPtr x = GetWindowDpiAwarenessContext(h);
        string aware = AreDpiAwarenessContextsEqual(x, new IntPtr(-4)) ? "per monitor v2" : new string[] { "unaware (stretched by Windows)", "system", "per monitor" }[Math.Max(0, GetAwarenessFromDpiAwarenessContext(x))];
        return String.Format("window {0},{1} {2}x{3}  client {4}x{5}  dpi {6}, {7}  style {8:X8}{9}{10}", w.Left, w.Top, w.Right - w.Left, w.Bottom - w.Top,
            c.Right - c.Left, c.Bottom - c.Top, GetDpiForWindow(h), aware, GetWindowLongPtr(h, -16).ToInt64(), IsZoomed(h) ? "  MAXIMISED" : "", IsIconic(h) ? "  MINIMISED" : "");
    }
    // Whether this window, and not one in front of it, is what shows there.
    public static bool Shows(IntPtr h, int x, int y) { Physical(); POINT p = new POINT(); p.X = x; p.Y = y; return GetAncestor(WindowFromPoint(p), 2) == h; }
    public static uint Dpi(IntPtr h) { return GetDpiForWindow(h); }
    public static bool Focus(IntPtr h) { SetForegroundWindow(h); System.Threading.Thread.Sleep(300); return GetForegroundWindow() == h; }
    public static void Command(IntPtr h, int sc) { SendMessage(h, 0x0112, new IntPtr(sc), IntPtr.Zero); }
    public static long HitTest(IntPtr h, int x, int y) { Physical(); return SendMessage(h, 0x0084, IntPtr.Zero, new IntPtr((y << 16) | (x & 0xFFFF))).ToInt64(); }
    public static void Keys(params byte[] vks) {
        foreach (byte k in vks) { keybd_event(k, 0, k == 0x26 || k == 0x25 ? 1u : 0u, UIntPtr.Zero); System.Threading.Thread.Sleep(40); }
        for (int i = vks.Length - 1; i >= 0; i--) keybd_event(vks[i], 0, vks[i] == 0x26 || vks[i] == 0x25 ? 3u : 2u, UIntPtr.Zero);
    }
    public static void Drag(int x0, int y0, int x1, int y1) {
        Physical(); SetCursorPos(x0, y0); System.Threading.Thread.Sleep(150);
        mouse_event(2, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(150);
        for (int i = 1; i <= 30; i++) { SetCursorPos(x0 + (x1 - x0) * i / 30, y0 + (y1 - y0) * i / 30); System.Threading.Thread.Sleep(20); }
        System.Threading.Thread.Sleep(700); mouse_event(4, 0, 0, 0, UIntPtr.Zero);
    }
    public static bool Maximised(IntPtr h) { return IsZoomed(h); }
    public static void ShowMaximised(IntPtr h) { ShowWindowAsync(h, 3); }
    public static void Click(int x, int y) {
        Physical(); SetCursorPos(x, y); System.Threading.Thread.Sleep(150);
        mouse_event(2, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(80); mouse_event(4, 0, 0, 0, UIntPtr.Zero);
    }
    public static void DoubleClick(int x, int y) {
        Physical(); SetCursorPos(x, y); System.Threading.Thread.Sleep(300);
        for (int i = 0; i < 2; i++) {
            mouse_event(2, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(40); mouse_event(4, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(80);
        }
    }
    public static void Move(int x, int y) { Physical(); SetCursorPos(x, y); }
    public static System.Drawing.Bitmap Capture(int x, int y, int w, int h) {
        Physical();
        System.Drawing.Bitmap shot = new System.Drawing.Bitmap(w, h, System.Drawing.Imaging.PixelFormat.Format24bppRgb);
        using (System.Drawing.Graphics g = System.Drawing.Graphics.FromImage(shot)) {
            IntPtr dst = g.GetHdc(), screen = GetDC(IntPtr.Zero);
            BitBlt(dst, 0, 0, w, h, screen, x, y, 0x00CC0020 | 0x40000000);
            ReleaseDC(IntPtr.Zero, screen); g.ReleaseHdc(dst);
        }
        return shot;
    }
}
'@

$steps = @{ 100 = 0; 125 = 1; 150 = 2; 175 = 3; 200 = 4 }
$CTRL = 0x11; $M = 0x4D; $WIN = 0x5B; $LEFT = 0x25; $UP = 0x26
$bad = New-Object System.Collections.ArrayList
function Note($text) { Write-Host $text }
function Fail($text) { [void]$bad.Add($text); Write-Host "[FAIL] $text" }
function Shot($name, $x, $y, $w, $h, [switch] $Log) {
  $b = [Desk]::Capture($x, $y, $w, $h)
  $file = Join-Path $Out "$name.png"
  $b.Save($file, [System.Drawing.Imaging.ImageFormat]::Png)
  if ($Log) {
    Write-Host "BASE64 $name.png"
    $text = [Convert]::ToBase64String([IO.File]::ReadAllBytes($file))
    for ($i = 0; $i -lt $text.Length; $i += 4000) { Write-Host $text.Substring($i, [Math]::Min(4000, $text.Length - $i)) }
    Write-Host 'END'
  }
}
function Set-Scale($scale) {
  [void][Desk]::SetScale($steps[$scale])
  Start-Sleep -Seconds 3
  return ([Desk]::ScreenDpi() -eq 96 * $scale / 100)
}
# This machine draws without a graphics card, so the app needs a while for some of it.
function Wait-Until([scriptblock] $Test, $Seconds) {
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while (-not (& $Test)) {
    if ($clock.Elapsed.TotalSeconds -gt $Seconds) { return $false }
    Start-Sleep -Milliseconds 100
  }
  return $true
}
# The app's own window shows, with more in it than its bare background.
function Test-Drawn($h) {
  $c = [Desk]::Client($h)
  $w = $c.Right - $c.Left; $t = $c.Bottom - $c.Top
  if ($w -lt 20 -or $t -lt 20 -or -not [Desk]::Shows($h, $c.Left + $w / 2, $c.Top + $t / 2)) { return $false }
  $b = [Desk]::Capture($c.Left, $c.Top, $w, $t)
  $seen = @{}; $light = 0
  for ($i = 0; $i -lt 200; $i++) {
    $x = [int]($i * ($w - 1) / 199)
    foreach ($y in [int]($i * ($t - 1) / 199), [int]((199 - $i) * ($t - 1) / 199)) {
      $p = $b.GetPixel($x, $y); $seen[$p.ToArgb()] = 1
      if ($p.GetBrightness() -gt 0.5) { $light++ }
    }
  }
  # The app's name in the title bar: light letters on a dark ground. Before the
  # first picture there is only a dark window, or the desktop shows through.
  $k = [Desk]::Dpi($h) / 96; $letters = 0; $ground = 0
  for ($x = [int](42 * $k); $x -lt [int](107 * $k); $x++) {
    for ($y = [int](10 * $k); $y -lt [int](28 * $k); $y++) {
      $l = $b.GetPixel($x, $y).GetBrightness()
      if ($l -gt 0.8) { $letters++ } elseif ($l -lt 0.5) { $ground++ }
    }
  }
  $b.Dispose()
  # Mostly light: that's still the desktop behind it.
  return ($seen.Count -ge 12 -and $light -lt 100 -and $letters -ge 30 -and $ground -gt 3 * $letters)
}
# What an ordinary window's maximise button does here: whether this machine shows the menu of layouts at all.
function Test-Ordinary {
  $f = New-Object System.Windows.Forms.Form
  $f.Text = 'An ordinary window'; $f.StartPosition = 'Manual'; $f.Location = New-Object System.Drawing.Point 200, 120; $f.Size = New-Object System.Drawing.Size 700, 420
  $f.Show(); $f.Activate()
  $wait = { param($ms) $c = [Diagnostics.Stopwatch]::StartNew(); while ($c.ElapsedMilliseconds -lt $ms) { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 10 } }
  & $wait 800
  $r = [Desk]::Rect($f.Handle); $k = [Desk]::Dpi($f.Handle) / 96
  $x = $r.Right - [int](76 * $k); $y = $r.Top + [int](16 * $k)
  Note "an ordinary window's maximise button: hit test $([Desk]::HitTest($f.Handle, $x, $y))"
  [Desk]::Move($x - 200, $y + 100); & $wait 300
  for ($i = 5; $i -ge 0; $i--) { [Desk]::Move($x - $i, $y); & $wait 40 }
  & $wait 2500
  Shot 'ordinary-snap-menu' ($r.Right - [int](420 * $k)) $r.Top ([int](520 * $k)) ([int](320 * $k)) -Log
  $f.Close()
}
# The middle of the maximise button.
function Max-Button($h) {
  $c = [Desk]::Client($h); $k = [Desk]::Dpi($h) / 96
  return @(($c.Right - [int](68 * $k)), ($c.Top + [int](20 * $k)))
}
# How light the maximise button is around its picture: more when the pointer is on it.
function Button-Light($h) {
  $c = [Desk]::Client($h); $k = [Desk]::Dpi($h) / 96
  $b = [Desk]::Capture($c.Right - [int](90 * $k), $c.Top, [int](44 * $k), [int](38 * $k))
  $sum = 0.0; $n = 0
  for ($y = [int](7 * $k); $y -lt [int](32 * $k); $y++) {
    foreach ($x in 7, 9, 34, 36) { $sum += $b.GetPixel([int]($x * $k), $y).GetBrightness(); $n++ }
  }
  $b.Dispose()
  return $sum / $n
}
function Test-Ready($h) { $p = Max-Button $h; return ([Desk]::HitTest($h, $p[0], $p[1]) -eq 9) }
function Show-Log { Get-Content (Join-Path $Out 'scaling-stderr.log') -Tail 30 -Encoding UTF8 | ForEach-Object { Write-Host "    $_" } }
function Start-App($name) {
  $dir = Join-Path $env:RUNNER_TEMP "scaling-$name"
  New-Item -ItemType Directory -Force (Join-Path $dir 'config') | Out-Null
  [IO.File]::WriteAllText((Join-Path $dir 'config\settings.json'), '{"ui":{"native":{"window":{"x":60,"y":40,"width":1100,"height":600}}}}')
  $env:SPOTIDWID_HOME = $dir
  $env:SPOTIDWID_DEMO = '1'
  $env:SPOTIDWID_DEMO_OPEN = ''
  $env:RUST_LOG = 'warn,spotidwid::platform::frame=trace'
  $clock = [Diagnostics.Stopwatch]::StartNew()
  $p = Start-Process -FilePath $Exe -PassThru -NoNewWindow -RedirectStandardOutput (Join-Path $Out 'scaling-stdout.log') -RedirectStandardError (Join-Path $Out 'scaling-stderr.log')
  $null = $p.Handle
  do { Start-Sleep -Milliseconds 50; $h = [Desk]::MainWindow([uint32]$p.Id) } until ($h -ne [IntPtr]::Zero -or $p.HasExited -or $clock.Elapsed.TotalSeconds -gt 90)
  $open = $clock.Elapsed.TotalSeconds
  if ($h -eq [IntPtr]::Zero) { Fail "$name`: no window"; Show-Log; return @{ Process = $p; Window = $h } }
  $null = [Desk]::Focus($h)
  $drawn = Wait-Until { $p.HasExited -or (Test-Drawn $h) } 120
  $first = $clock.Elapsed.TotalSeconds
  $ready = Wait-Until { $p.HasExited -or (Test-Ready $h) } 60
  Note ("  window after {0:n1} s, drawn after {1:n1} s, ready after {2:n1} s" -f $open, $first, $clock.Elapsed.TotalSeconds)
  if (-not $drawn) { Fail "$name`: nothing drawn after $([int]$first) s"; Show-Log; Shot "blank-$name" 0 0 1920 1080 }
  if (-not $ready) { Fail "$name`: Windows doesn't know the maximise button (hit test $([Desk]::HitTest($h, (Max-Button $h)[0], (Max-Button $h)[1])), not 9): no snap menu"; Show-Log }
  Start-Sleep -Seconds 2
  return @{ Process = $p; Window = $h }
}
function Stop-App($app, $name) {
  if ($app.Process.HasExited) { Fail "$name`: the app ended by itself (code $($app.Process.ExitCode))" } else { Stop-Process -Id $app.Process.Id -Force; $app.Process.WaitForExit() }
}
function Size($h) { $c = [Desk]::Client($h); return @(($c.Right - $c.Left), ($c.Bottom - $c.Top)) }
# The Winamp player at its usual double size: a whole number of the screen's pixels for each of its own.
function Mini-Size($scale) { $k = [int][Math]::Floor(2 * $scale / 100 + 0.5); return @((275 * $k), (232 * $k)) }
function Check($h, $what, $want) {
  $null = Wait-Until { $size = Size $h; [Math]::Abs($size[0] - $want[0]) -le 1 -and [Math]::Abs($size[1] - $want[1]) -le 1 } 8
  $size = Size $h
  Note ("  {0,-36} {1}" -f $what, [Desk]::Describe($h))
  if ([Math]::Abs($size[0] - $want[0]) -gt 1 -or [Math]::Abs($size[1] - $want[1]) -gt 1) { Fail "$what`: $($size[0])x$($size[1]), not $($want[0])x$($want[1])" }
}
function Press($h, [byte[]] $keys, $seconds) { $null = [Desk]::Focus($h); [Desk]::Keys($keys); Start-Sleep -Seconds $seconds }
# Drags the Winamp player by its title.
function Drag-Mini($h, $x, $y) {
  $c = [Desk]::Client($h); $w = $c.Right - $c.Left
  [Desk]::Drag($c.Left + [int]($w * 0.3), $c.Top + [int]($w * 6 / 275), $x, $y); Start-Sleep -Seconds 2
}

Note "Fonts: $((Get-ChildItem C:\Windows\Fonts -Filter 'seg*' | ForEach-Object { $_.Name }) -join ', ')"
# Only the desktop behind the app: its light picture shows through a window that has nothing in it yet.
(New-Object -ComObject Shell.Application).MinimizeAll()
Start-Sleep -Seconds 1
foreach ($scale in $Scales) {
  $ok = Set-Scale $scale
  Note "=== $scale % (screen: $([Desk]::ScreenDpi()) dpi) ==="
  if (-not $ok) { Note "This screen doesn't do $scale %: skipped"; continue }
  if ($scale -eq $Scales[0]) { Test-Ordinary }
  $app = Start-App "$scale"
  $h = $app.Window
  if ($h -eq [IntPtr]::Zero) { continue }
  $k = $scale / 100
  $big = @((1100 * $k), (600 * $k))
  $mini = Mini-Size $scale
  Check $h 'big window' $big
  $c = [Desk]::Client($h)
  Shot "scale-$scale-whole" $c.Left $c.Top ($c.Right - $c.Left) ($c.Bottom - $c.Top)
  Shot "scale-$scale-left" $c.Left $c.Top ([int](440 * $k)) ([int](300 * $k)) -Log
  Shot "scale-$scale-right" ($c.Right - [int](330 * $k)) $c.Top ([int](330 * $k)) ([int](60 * $k)) -Log
  Shot "scale-$scale-bar" ($c.Left + [int](330 * $k)) ($c.Bottom - [int](90 * $k)) ([int](440 * $k)) ([int](90 * $k)) -Log

  # The maximise button: known to Windows (Start-App looked), and still a button of the app's.
  $x, $y = Max-Button $h
  if ([Desk]::HitTest($h, $c.Right - [int](20 * $k), $y) -ne 1) { Fail 'the close button is not an ordinary part of the window any more' }
  $null = [Desk]::Focus($h)
  [Desk]::Move($x - 200, $y + 100); Start-Sleep -Milliseconds 1500
  $plain = Button-Light $h
  [Desk]::Move($x - 3, $y); Start-Sleep -Milliseconds 150; [Desk]::Move($x, $y)
  if (-not (Wait-Until { (Button-Light $h) -gt $plain + 0.02 } 8)) { Fail "$scale %: the maximise button doesn't light up under the pointer ($(Button-Light $h), $plain before)" }
  Start-Sleep -Milliseconds 1500
  # Straight out of the window: no other part of it notices that.
  [Desk]::Move($x, [Math]::Max(0, $c.Top - 20))
  if (-not (Wait-Until { (Button-Light $h) -lt $plain + 0.02 } 8)) { Fail "$scale %: the maximise button stays lit when the pointer leaves ($(Button-Light $h), $plain before)" }
  [Desk]::Move($x - 3, $y); Start-Sleep -Milliseconds 150; [Desk]::Move($x, $y); Start-Sleep -Milliseconds 2500
  Shot "scale-$scale-snap-menu" ($c.Right - [int](420 * $k)) $c.Top ([int](520 * $k)) ([int](320 * $k)) -Log
  [Desk]::Click($x, $y)
  if (-not (Wait-Until { [Desk]::Maximised($h) } 10)) {
    Fail "$scale %: a click on the maximise button did nothing (hit test $([Desk]::HitTest($h, $x, $y)), its own window there: $([Desk]::Shows($h, $x, $y)))"
    Shot "scale-$scale-clicked" ($c.Right - [int](420 * $k)) $c.Top ([int](520 * $k)) ([int](320 * $k)) -Log
    Show-Log
  }
  Start-Sleep -Seconds 1
  Note ("  {0,-36} {1}" -f 'maximise button clicked', [Desk]::Describe($h))
  $c = [Desk]::Client($h)
  [Desk]::Move($c.Left + 300, $c.Top + 300); Start-Sleep -Milliseconds 300
  $x, $y = Max-Button $h
  [Desk]::Click($x, $y)
  if (-not (Wait-Until { -not [Desk]::Maximised($h) } 10)) { Fail "$scale %: a second click on the maximise button did nothing" }
  Check $h 'clicked again' $big
  # Every single click counts, also after Windows' menu of layouts has been open.
  if ($scale -eq $Scales[0]) {
    $lost = 0
    foreach ($i in 1..20) {
      $was = [Desk]::Maximised($h)
      $x, $y = Max-Button $h
      [Desk]::Move($x, $y); Start-Sleep -Milliseconds $(if ($i % 4 -eq 0) { 1500 } else { 100 })
      [Desk]::Click($x, $y)
      if (-not (Wait-Until { [Desk]::Maximised($h) -ne $was } 5)) { $lost++; Note "  click $i was lost"; Show-Log }
      Start-Sleep -Milliseconds 400
    }
    if ($lost) { Fail "$scale %: $lost of 20 clicks on the maximise button were lost" } else { Note '  20 clicks on the maximise button, none lost' }
    if ([Desk]::Maximised($h)) { [Desk]::Command($h, 0xF120); Start-Sleep -Seconds 1 }
    Check $h 'after twenty clicks' $big
  }

  # The free parts of the title bar take a double click: beside the search and right under it.
  foreach ($spot in @(400, 18), @(540, 36)) {
    foreach ($to in $true, $false) {
      $c = [Desk]::Client($h)
      [Desk]::DoubleClick($c.Left + [int]($spot[0] * $k), $c.Top + [int]($spot[1] * $k))
      if (-not (Wait-Until { [Desk]::Maximised($h) -eq $to } 6)) { Fail "$scale %: a double click on the title bar at $($spot -join ', ') did nothing (maximised should be $to)"; Show-Log }
      Start-Sleep -Milliseconds 900
    }
  }
  Check $h 'title bar double-clicked' $big

  Press $h @($CTRL, $M) 3
  Check $h 'Winamp player' $mini
  $c = [Desk]::Client($h)
  Shot "scale-$scale-mini" $c.Left $c.Top ($c.Right - $c.Left) ($c.Bottom - $c.Top)
  [Desk]::Command($h, 0xF030); Start-Sleep -Seconds 2
  Check $h '  maximised by a menu' $mini
  [Desk]::ShowMaximised($h); Start-Sleep -Seconds 2
  Check $h '  maximised by another program' $mini
  Press $h @($WIN, $UP) 2
  Check $h '  Windows key and Up' $mini
  Press $h @($WIN, $LEFT) 2
  Check $h '  Windows key and Left' $mini
  Drag-Mini $h 700 0
  Check $h '  dragged to the top' $mini
  Drag-Mini $h 0 300
  Check $h '  dragged to the left' $mini
  Drag-Mini $h 500 200
  Check $h '  dragged away again' $mini
  [Desk]::Command($h, 0xF020); Start-Sleep -Seconds 1
  [Desk]::Command($h, 0xF120); Start-Sleep -Seconds 1
  Check $h '  minimised and back' $mini
  Press $h @($CTRL, $M) 3
  Check $h 'big window again' $big

  # From the side of the screen it was snapped to.
  Press $h @($WIN, $LEFT) 2
  [Desk]::Keys(0x1B); Start-Sleep -Seconds 1
  Note ("  {0,-36} {1}" -f 'snapped to the left', [Desk]::Describe($h))
  $side = Size $h
  Press $h @($CTRL, $M) 3
  Check $h '  Winamp player from there' $mini
  Drag-Mini $h 700 300
  Check $h '  dragged' $mini
  Press $h @($CTRL, $M) 3
  Check $h '  big window again' $side
  # And from maximised.
  [Desk]::Command($h, 0xF030); Start-Sleep -Seconds 2
  Press $h @($CTRL, $M) 3
  Check $h 'Winamp player from maximised' $mini
  Drag-Mini $h 700 300
  Check $h '  dragged' $mini
  Press $h @($CTRL, $M) 3
  Note ("  {0,-36} {1}" -f '  back', [Desk]::Describe($h))
  if (-not (Wait-Until { [Desk]::Maximised($h) } 8)) { Fail "$scale %: the big window didn't come back maximised" }
  Stop-App $app "$scale %"
}

# Another scaling (or a move to a screen that has one) while it's open.
if (Set-Scale 100) {
  Note '=== The scaling changes while the app is open ==='
  $app = Start-App 'change'
  $h = $app.Window
  if ($h -ne [IntPtr]::Zero) {
    foreach ($scale in 150, 100, 125) {
      if (-not (Set-Scale $scale)) { continue }
      if (-not (Wait-Until { [Desk]::Dpi($h) -eq 96 * $scale / 100 } 20)) { Fail "the app didn't take the change to $scale %" }
      Check $h "big window, now $scale %" @((1100 * $scale / 100), (600 * $scale / 100))
    }
    Press $h @($CTRL, $M) 3
    Check $h 'Winamp player at 125 %' (Mini-Size 125)
    foreach ($scale in 100, 150, 100) {
      if (-not (Set-Scale $scale)) { continue }
      Check $h "  now $scale %" (Mini-Size $scale)
    }
    Press $h @($CTRL, $M) 3
    Note ("  {0,-36} {1}" -f 'big window again', [Desk]::Describe($h))
    Stop-App $app 'change'
  }
}
$null = [Desk]::SetScale(0)
Note "=== $($bad.Count) problem(s) ==="
foreach ($b in $bad) { Note "- $b" }
exit $(if ($bad.Count) { 1 } else { 0 })
