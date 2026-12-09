Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class ThreadNames {
 [DllImport("kernel32.dll", SetLastError=true)] public static extern IntPtr OpenThread(uint access, bool inherit, uint id);
 [DllImport("kernel32.dll")] public static extern int GetThreadDescription(IntPtr h, out IntPtr text);
 [DllImport("kernel32.dll")] public static extern IntPtr LocalFree(IntPtr h);
 [DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr h);
 public static string Name(uint id) { IntPtr h=OpenThread(0x0800,false,id); if(h==IntPtr.Zero)return null; try {IntPtr s; if(GetThreadDescription(h,out s)!=0)return null; try{return Marshal.PtrToStringUni(s);} finally{LocalFree(s);}}finally{CloseHandle(h);} }
}
'@
$rows=@()
foreach($p in (Get-Process -Name 'lol-companion','msedgewebview2','League of Legends' -ErrorAction SilentlyContinue)) {
 foreach($t in $p.Threads) {try {$rows+=@{pid=$p.Id;process=$p.ProcessName;tid=$t.Id;name=[ThreadNames]::Name($t.Id);cpuMs=$t.TotalProcessorTime.TotalMilliseconds;start=$t.StartTime.ToUniversalTime().ToString('o')}}catch{}}
}
@{utc=[DateTime]::UtcNow.ToString('o');threads=$rows;affinities=@(Get-Process -Name 'lol-companion','msedgewebview2','League of Legends' -ErrorAction SilentlyContinue | Select-Object Id,ProcessName,@{n='affinity';e={$_.ProcessorAffinity.ToInt64()}})} | ConvertTo-Json -Depth 6 | Set-Content (Join-Path $PSScriptRoot 'PerfProcs-thread-names.json')
