# TẠM THỜI: tìm chỗ khựng khi cuộn. Xóa trước khi gộp.
param([string]$Exe, [string]$Ten)
$ErrorActionPreference = "Stop"
Add-Type @"
using System; using System.Diagnostics; using System.Runtime.InteropServices;
public static class Tam {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, IntPtr b);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr w, int id);
    [DllImport("user32.dll")] public static extern bool RedrawWindow(IntPtr w, IntPtr area, IntPtr region, uint flags);
    [DllImport("kernel32.dll")] static extern bool QueryProcessCycleTime(IntPtr process, out ulong cycles);
    static double Time(Action action, string name, Stopwatch all, IntPtr process, IntPtr other) {
        ulong before, after; QueryProcessCycleTime(process, out before);
        var watch = Stopwatch.StartNew(); action(); var ms = watch.Elapsed.TotalMilliseconds;
        QueryProcessCycleTime(process, out after);
        if (ms >= 30) Console.WriteLine("  Khung {0:n0} ms o {1}, {2:n2} giay, app dung {3:n0} trieu chu ky", ms, name, all.Elapsed.TotalSeconds, (after - before) / 1e6);
        return ms;
    }
    public static void Run(IntPtr window, IntPtr process, int seconds) {
        var list = GetDlgItem(window, 101); var all = Stopwatch.StartNew(); int index = 0;
        var worst = new double[3];
        while (all.Elapsed.TotalSeconds < seconds) {
            index++;
            worst[0] = Math.Max(worst[0], Time(() => SendMessage(window, 0, IntPtr.Zero, IntPtr.Zero), "hoi", all, process, list));
            worst[1] = Math.Max(worst[1], Time(() => SendMessage(list, 0x1014, IntPtr.Zero, (IntPtr)(index % 20 < 10 ? 69 : -69)), "cuon", all, process, list));
            worst[2] = Math.Max(worst[2], Time(() => RedrawWindow(list, IntPtr.Zero, IntPtr.Zero, 0x101), "ve", all, process, list));
            System.Threading.Thread.Sleep(5);
        }
        Console.WriteLine("  Cham nhat: hoi {0:n1}, cuon {1:n1}, ve {2:n1} ms, {3} luot", worst[0], worst[1], worst[2], index);
    }
}
"@
Write-Host "== $Ten"
$helpers = @()
$app = Start-Process (Resolve-Path $Exe).Path -PassThru
try {
    $null = $app.Handle
    Start-Sleep 1
    $helpers = @(foreach ($index in 1..200) { Start-Process ping -ArgumentList "-n 600 127.0.0.1" -WindowStyle Hidden -PassThru })
    Start-Sleep 4
    $app.Refresh()
    $null = [Tam]::SendMessage($app.MainWindowHandle, 0x111, [IntPtr]204, [IntPtr]::Zero)
    [Tam]::Run($app.MainWindowHandle, $app.Handle, 15)
} finally {
    $helpers | Stop-Process -Force -ErrorAction SilentlyContinue
    $null = $app.CloseMainWindow(); $null = $app.WaitForExit(5000)
}
