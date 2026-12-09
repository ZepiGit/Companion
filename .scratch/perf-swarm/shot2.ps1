param([string]$Prefix)
# Read-only: (1) screen copy via BitBlt SRCCOPY|CAPTUREBLT so layered windows are
# included, (2) PrintWindow(PW_RENDERFULLCONTENT) of the overlay window alone.
# Sends no input, changes no focus.
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(IntPtr c, string t);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint f);
  [DllImport("user32.dll")] public static extern IntPtr GetDC(IntPtr h);
  [DllImport("user32.dll")] public static extern int ReleaseDC(IntPtr h, IntPtr dc);
  [DllImport("gdi32.dll")] public static extern bool BitBlt(IntPtr d, int x, int y, int w, int h, IntPtr s, int sx, int sy, uint op);
}
"@
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
$g = [System.Drawing.Graphics]::FromImage($bmp); $dst = $g.GetHdc(); $src = [W]::GetDC([IntPtr]::Zero)
$ok1 = [W]::BitBlt($dst, 0, 0, $b.Width, $b.Height, $src, $b.X, $b.Y, 0x00CC0020 -bor 0x40000000)
[W]::ReleaseDC([IntPtr]::Zero, $src) | Out-Null; $g.ReleaseHdc($dst); $g.Dispose()
$bmp.Save("$Prefix-screen.png", [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
"screen bitblt ok=$ok1"
$h = [W]::FindWindowW([IntPtr]::Zero, "LoL Companion Overlay")
if ($h -eq [IntPtr]::Zero) { "overlay window not found"; exit }
$win = New-Object System.Drawing.Bitmap $b.Width, $b.Height, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$g2 = [System.Drawing.Graphics]::FromImage($win); $hdc = $g2.GetHdc()
$ok2 = [W]::PrintWindow($h, $hdc, 2); $g2.ReleaseHdc($hdc); $g2.Dispose()
$win.Save("$Prefix-overlay.png", [System.Drawing.Imaging.ImageFormat]::Png); $win.Dispose()
"printwindow ok=$ok2"
