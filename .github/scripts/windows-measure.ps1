# What the app costs on this machine: start, memory and processor time, in demo
# mode (made-up songs, so no account and no sound). Prints one MEASURE line.
# The machine draws without a graphics card, so compare versions with each
# other here, not with a real computer.
param(
  [Parameter(Mandatory = $true)] [string] $Exe,
  [string] $Name = 'app',
  [int] $Seconds = 15
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;

public static class Look {
    public delegate bool EnumProc(IntPtr hwnd, IntPtr lParam);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr lParam);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hwnd, ref POINT p);
    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr hwnd, uint flags);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr hwnd, int cmd);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint f, UIntPtr e);
    public static void Key(byte vk) { keybd_event(vk, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(50); keybd_event(vk, 0, 2, UIntPtr.Zero); }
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
    // Whether the app's name stands in its title bar: light letters on a dark
    // ground. Before the first picture the window is empty, or the desktop
    // shows through.
    public static bool Drawn(IntPtr h) {
        double k = GetDpiForWindow(h) / 96.0; int w = (int)(65 * k), t = (int)(18 * k);
        POINT p = new POINT(); p.X = (int)(42 * k); p.Y = (int)(10 * k);
        if (!ClientToScreen(h, ref p) || GetAncestor(WindowFromPoint(p), 2) != h) return false;
        int letters = 0, ground = 0;
        using (System.Drawing.Bitmap b = new System.Drawing.Bitmap(w, t)) {
            using (System.Drawing.Graphics g = System.Drawing.Graphics.FromImage(b)) g.CopyFromScreen(p.X, p.Y, 0, 0, b.Size);
            for (int x = 0; x < w; x++) for (int y = 0; y < t; y++) {
                float light = b.GetPixel(x, y).GetBrightness();
                if (light > 0.8f) letters++; else if (light < 0.5f) ground++;
            }
        }
        return letters >= 30 && ground > 3 * letters;
    }
}
'@
$null = [Look]::SetProcessDPIAware()
function Cpu($p, $seconds) {
  $p.Refresh(); $a = $p.TotalProcessorTime.TotalSeconds; Start-Sleep -Seconds $seconds
  $p.Refresh(); return 100 * ($p.TotalProcessorTime.TotalSeconds - $a) / $seconds
}
# Only the desktop behind the app: its light picture shows through an empty window.
(New-Object -ComObject Shell.Application).MinimizeAll()
$log = Join-Path $env:RUNNER_TEMP "measure-$Name.log"
$env:RUST_LOG = 'warn,spotidwid::gfx::programs=debug'
$starts = @()
foreach ($round in 1..3) {
  $env:SPOTIDWID_HOME = Join-Path $env:RUNNER_TEMP "measure-$Name"
  $env:SPOTIDWID_DEMO = '1'
  $env:SPOTIDWID_DEMO_OPEN = ''
  # Smaller than this machine's screen: in the middle of it, the usual size has its title above the top edge.
  New-Item -ItemType Directory -Force (Join-Path $env:SPOTIDWID_HOME 'config') | Out-Null
  [IO.File]::WriteAllText((Join-Path $env:SPOTIDWID_HOME 'config\settings.json'), '{"ui":{"native":{"window":{"x":10,"y":10,"width":1000,"height":640}}}}')
  $clock = [Diagnostics.Stopwatch]::StartNew()
  $p = Start-Process -FilePath $Exe -PassThru -RedirectStandardError $log
  $null = $p.Handle
  do { Start-Sleep -Milliseconds 20; $h = [Look]::MainWindow([uint32]$p.Id) } until ($h -ne [IntPtr]::Zero -or $p.HasExited -or $clock.Elapsed.TotalSeconds -gt 60)
  $window = $clock.Elapsed.TotalSeconds
  if ($h -eq [IntPtr]::Zero) { throw "$Name showed no window" }
  $null = [Look]::SetForegroundWindow($h)
  while (-not [Look]::Drawn($h) -and $clock.Elapsed.TotalSeconds -lt 120) { Start-Sleep -Milliseconds 20 }
  if ($clock.Elapsed.TotalSeconds -ge 120) { throw "$Name`: its title never showed" }
  $starts += , @($window, $clock.Elapsed.TotalSeconds)
  if ($round -lt 3) { Start-Sleep -Seconds 1; Stop-Process -Id $p.Id -Force; $p.WaitForExit() }
}
# The first start reads the program from disk; the last two are the usual ones.
$last = $starts[2]
Start-Sleep -Seconds 10
$playing = Cpu $p $Seconds
$p.Refresh(); $private = $p.PrivateMemorySize64 / 1MB; $working = $p.WorkingSet64 / 1MB
$null = [Look]::SetForegroundWindow($h); Start-Sleep -Milliseconds 300
[Look]::Key(0x20); Start-Sleep -Seconds 4
$paused = Cpu $p $Seconds
$null = [Look]::ShowWindowAsync($h, 6); Start-Sleep -Seconds 3
$hidden = Cpu $p $Seconds
$size = (Get-Item $Exe).Length / 1MB
Write-Host ("MEASURE {0}: first picture after {1:n2} s, later {3:n2} s (window {2:n2} s); memory {4:n0} MB private, {5:n0} MB in use; processor {6:n1} % playing, {7:n1} % paused, {8:n1} % minimised (100 % = one core); program {9:n1} MB" -f $Name, $starts[0][1], $last[0], $last[1], $private, $working, $playing, $paused, $hidden, $size)
Stop-Process -Id $p.Id -Force
# How long the graphics card's programs took to make, where the app says so.
$made = @(Get-Content $log -Encoding UTF8 | Where-Object { $_ -match '\] (.+ took \d+ ms) to make' } | ForEach-Object { $Matches[1] })
if ($made) { Write-Host ("  made: {0}" -f ($made -join ', ')) }
