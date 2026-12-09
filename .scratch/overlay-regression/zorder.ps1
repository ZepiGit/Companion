# Read-only: lists visible top-level windows top-to-bottom (EnumWindows order)
# down to League's game window. Sends nothing to any window.
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices; using System.Collections.Generic;
public static class Z {
  public delegate bool P(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(P p, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern long GetWindowLongPtr(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int a, out int v, int s);
  [DllImport("user32.dll")] public static extern bool GetLayeredWindowAttributes(IntPtr h, out uint key, out byte alpha, out uint flags);
  public struct RECT { public int L, T, R, B; }
  public static List<string> Run() {
    var o = new List<string>(); int i = 0; IntPtr fg = GetForegroundWindow();
    EnumWindows((h, l) => {
      if (!IsWindowVisible(h)) return true;
      var t = new StringBuilder(256); GetWindowText(h, t, 256);
      var c = new StringBuilder(256); GetClassName(h, c, 256);
      uint pid; GetWindowThreadProcessId(h, out pid); RECT r; GetWindowRect(h, out r);
      long ex = GetWindowLongPtr(h, -20); int cloaked; DwmGetWindowAttribute(h, 14, out cloaked, 4);
      uint key; byte a; uint fl; bool lay = GetLayeredWindowAttributes(h, out key, out a, out fl);
      o.Add(String.Format("{0,3} {1} pid={2} ex=0x{3:X8} topmost={4} layered={5} lwa={6} cloaked={7} rect={8},{9},{10}x{11} class='{12}' title='{13}'",
        i++, h == fg ? "FG" : "  ", pid, ex, (ex & 8) != 0, (ex & 0x80000) != 0, lay ? ("a=" + a + " f=" + fl) : "-", cloaked, r.L, r.T, r.R - r.L, r.B - r.T, c, t));
      return !t.ToString().StartsWith("League of Legends (TM)");
    }, IntPtr.Zero);
    return o;
  }
}
"@
[Z]::Run() | Select-Object -First 40
