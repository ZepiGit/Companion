# Experiment on Companion's OWN overlay window only: give the layered window
# explicit attributes (alpha 255) so DWM composes its later frames.
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class L {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(IntPtr c, string t);
  [DllImport("user32.dll", SetLastError=true)] public static extern bool SetLayeredWindowAttributes(IntPtr h, uint key, byte a, uint f);
  [DllImport("user32.dll")] public static extern bool GetLayeredWindowAttributes(IntPtr h, out uint key, out byte a, out uint f);
}
"@
$h = [L]::FindWindowW([IntPtr]::Zero, "LoL Companion Overlay")
if ($h -eq [IntPtr]::Zero) { "overlay window not found"; exit 1 }
$ok = [L]::SetLayeredWindowAttributes($h, 0, 255, 2)
$err = [Runtime.InteropServices.Marshal]::GetLastWin32Error()
$k = 0; $a = 0; $f = 0
$got = [L]::GetLayeredWindowAttributes($h, [ref]$k, [ref]$a, [ref]$f)
"set ok=$ok err=$err; get ok=$got alpha=$a flags=$f"
