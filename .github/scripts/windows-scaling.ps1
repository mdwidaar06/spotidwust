# Starts the app at several display scales and looks at it from Windows' side:
# is it drawn at the screen's own resolution, and does the Winamp player keep
# its size when Windows tries to maximise or snap it? Writes close-ups to $Out
# and to the log (as base64, since the artifact host isn't always reachable).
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
    public static bool Focus(IntPtr h) { SetForegroundWindow(h); System.Threading.Thread.Sleep(300); return GetForegroundWindow() == h; }
    public static void Command(IntPtr h, int sc) { SendMessage(h, 0x0112, new IntPtr(sc), IntPtr.Zero); }
    public static long HitTest(IntPtr h, int x, int y) { Physical(); return SendMessage(h, 0x0084, IntPtr.Zero, new IntPtr((y << 16) | (x & 0xFFFF))).ToInt64(); }
    public static void Keys(params byte[] vks) {
        foreach (byte k in vks) { keybd_event(k, 0, k == 0x26 ? 1u : 0u, UIntPtr.Zero); System.Threading.Thread.Sleep(40); }
        for (int i = vks.Length - 1; i >= 0; i--) keybd_event(vks[i], 0, vks[i] == 0x26 ? 3u : 2u, UIntPtr.Zero);
    }
    public static void Drag(int x0, int y0, int x1, int y1) {
        Physical(); SetCursorPos(x0, y0); System.Threading.Thread.Sleep(150);
        mouse_event(2, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(150);
        for (int i = 1; i <= 30; i++) { SetCursorPos(x0 + (x1 - x0) * i / 30, y0 + (y1 - y0) * i / 30); System.Threading.Thread.Sleep(20); }
        System.Threading.Thread.Sleep(700); mouse_event(4, 0, 0, 0, UIntPtr.Zero);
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
function Start-App($scale, $open) {
  $dir = Join-Path $env:RUNNER_TEMP "scaling-$scale-$open"
  New-Item -ItemType Directory -Force (Join-Path $dir 'config') | Out-Null
  [IO.File]::WriteAllText((Join-Path $dir 'config\settings.json'), '{"ui":{"native":{"window":{"x":60,"y":40,"width":1100,"height":600}}}}')
  $env:SPOTIDWID_HOME = $dir
  $env:SPOTIDWID_DEMO = '1'
  $env:SPOTIDWID_DEMO_OPEN = $open
  $p = Start-Process -FilePath $Exe -PassThru -NoNewWindow -RedirectStandardOutput (Join-Path $Out 'scaling-stdout.log') -RedirectStandardError (Join-Path $Out 'scaling-stderr.log')
  $null = $p.Handle
  $until = (Get-Date).AddSeconds(90)
  do { Start-Sleep -Milliseconds 500; $h = [Desk]::MainWindow([uint32]$p.Id) } until ($h -ne [IntPtr]::Zero -or $p.HasExited -or (Get-Date) -gt $until)
  Start-Sleep -Seconds 6
  return @{ Process = $p; Window = [Desk]::MainWindow([uint32]$p.Id) }
}
# The Winamp player's size, in Winamp's own pixels: 275 wide, a whole number of the screen's pixels each.
function Check-Mini($h, $what, $want) {
  $r = [Desk]::Client($h); $w = $r.Right - $r.Left; $t = $r.Bottom - $r.Top
  Note ("  {0,-34} {1}" -f $what, [Desk]::Describe($h))
  if ($want -and ($w -ne $want[0] -or $t -ne $want[1])) { Fail "$what`: the Winamp player is ${w}x${t}, not $($want[0])x$($want[1])" }
  return @($w, $t)
}

Note "Fonts: $((Get-ChildItem C:\Windows\Fonts -Filter 'seg*' | ForEach-Object { $_.Name }) -join ', ')"
foreach ($scale in $Scales) {
  $ok = [Desk]::SetScale($steps[$scale])
  Start-Sleep -Seconds 3
  $dpi = [Desk]::ScreenDpi()
  Note "=== $scale % (screen: $dpi dpi$(if (-not $ok) { ', the call was refused' })) ==="
  if ($dpi -ne 96 * $scale / 100) { Note "This screen doesn't do $scale %: skipped"; continue }
  $app = Start-App $scale ''
  $h = $app.Window
  if ($h -eq [IntPtr]::Zero) { Fail "$scale %: no window"; Get-Content (Join-Path $Out 'scaling-stderr.log') -Tail 20; continue }
  Note "  big window: $([Desk]::Describe($h))"
  $c = [Desk]::Client($h)
  $k = $scale / 100
  Shot "scale-$scale-whole" $c.Left $c.Top ($c.Right - $c.Left) ($c.Bottom - $c.Top)
  Shot "scale-$scale-left" $c.Left $c.Top ([int](440 * $k)) ([int](300 * $k)) -Log
  Shot "scale-$scale-right" ($c.Right - [int](330 * $k)) $c.Top ([int](330 * $k)) ([int](60 * $k)) -Log
  Shot "scale-$scale-bar" ($c.Left + [int](330 * $k)) ($c.Bottom - [int](90 * $k)) ([int](440 * $k)) ([int](90 * $k)) -Log
  Note "  hit test on the maximise button: $([Desk]::HitTest($h, $c.Right - [int](68 * $k), $c.Top + [int](20 * $k))) (9: Windows' snap menu)"

  Note "  focus: $([Desk]::Focus($h))"
  [Desk]::Keys(0x11, 0x4D); Start-Sleep -Seconds 3
  $size = Check-Mini $h 'Ctrl M' $null
  if ($size[0] % 275 -ne 0) { Fail "$scale %: the Winamp player is $($size[0]) wide, not a multiple of 275" }
  $c = [Desk]::Client($h)
  Shot "scale-$scale-mini" $c.Left $c.Top $size[0] $size[1]
  [Desk]::Command($h, 0xF030); Start-Sleep -Seconds 2
  $null = Check-Mini $h 'maximised by a program' $size
  [Desk]::Command($h, 0xF120); Start-Sleep -Seconds 1
  $c = [Desk]::Client($h)
  [Desk]::Drag($c.Left + [int]($size[0] / 2), $c.Top + [int](6 * $size[0] / 275), $c.Left + [int]($size[0] / 2), 0); Start-Sleep -Seconds 2
  $null = Check-Mini $h 'dragged to the top of the screen' $size
  [Desk]::Command($h, 0xF120); Start-Sleep -Seconds 1
  $c = [Desk]::Client($h)
  [Desk]::Drag($c.Left + [int]($size[0] / 2), $c.Top + [int](6 * $size[0] / 275), 0, 400); Start-Sleep -Seconds 2
  $null = Check-Mini $h 'dragged to the left edge' $size
  [Desk]::Keys(0x5B, 0x26); Start-Sleep -Seconds 2
  $null = Check-Mini $h 'Windows key and Up' $size
  [Desk]::Command($h, 0xF120); Start-Sleep -Seconds 1
  [Desk]::Command($h, 0xF020); Start-Sleep -Seconds 1
  [Desk]::Command($h, 0xF120); Start-Sleep -Seconds 1
  $null = Check-Mini $h 'minimised and back' $size
  $null = [Desk]::Focus($h)
  [Desk]::Keys(0x11, 0x4D); Start-Sleep -Seconds 3
  Note ("  {0,-34} {1}" -f 'big window again', [Desk]::Describe($h))
  $c = [Desk]::Client($h)
  if (-not $app.Process.HasExited -and (($c.Right - $c.Left) -ne 1100 * $k -or ($c.Bottom - $c.Top) -ne 600 * $k)) { Fail "$scale %: the big window came back as $($c.Right - $c.Left)x$($c.Bottom - $c.Top)" }
  # Maximised, to the Winamp player and back.
  [Desk]::Command($h, 0xF030); Start-Sleep -Seconds 2
  $null = [Desk]::Focus($h)
  [Desk]::Keys(0x11, 0x4D); Start-Sleep -Seconds 3
  $null = Check-Mini $h 'Ctrl M from maximised' $size
  [Desk]::Keys(0x11, 0x4D); Start-Sleep -Seconds 3
  Note ("  {0,-34} {1}" -f 'back to maximised', [Desk]::Describe($h))
  if ($app.Process.HasExited) { Fail "$scale %: the app ended by itself (code $($app.Process.ExitCode))" } else { Stop-Process -Id $app.Process.Id -Force }
}
$null = [Desk]::SetScale(0)
Note "=== $($bad.Count) problem(s) ==="
foreach ($b in $bad) { Note "- $b" }
exit $(if ($bad.Count) { 1 } else { 0 })
