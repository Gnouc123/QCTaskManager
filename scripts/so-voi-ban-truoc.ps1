# So bản vừa build với bản đang phát hành: tốc độ mở, RAM riêng, CPU. Hai bản chạy xen kẽ, lấy số giữa.
# Máy ảo GitHub chỉ để phát hiện bản nặng hơn, không để kết luận cho máy đích.
param([string]$Exe = "target\x86_64-pc-windows-msvc\release\qctaskmanager.exe", [int]$Opens = 10, [int]$Rounds = 6, [int]$Seconds = 5)
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
# Mạng của máy ảo có lúc đứt giữa chừng: thử tối đa 3 lần, lần cuối vẫn lỗi thì báo lỗi.
function Save-File($Url, $Path) {
    foreach ($try in 1..3) {
        try { Invoke-WebRequest $Url -OutFile $Path -UseBasicParsing; return }
        catch { if ($try -eq 3) { throw }; Write-Host "Tải lỗi lần ${try}: $_"; Start-Sleep (15 * $try) }
    }
}
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
Add-Type @"
using System; using System.Diagnostics; using System.Runtime.InteropServices; using System.Threading;
public static class So {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string name, string title);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr w, int id);
    [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, IntPtr b);
    [DllImport("kernel32.dll")] static extern bool QueryProcessCycleTime(IntPtr process, out ulong cycles);
    public static ulong Cycles(IntPtr process) { ulong cycles; QueryProcessCycleTime(process, out cycles); return cycles; }
    // Mili giây tới lúc hiện cửa sổ và tới lúc danh sách có dữ liệu.
    public static double[] Wait(Stopwatch watch) {
        double shown = 0;
        while (watch.ElapsedMilliseconds < 20000) {
            var window = FindWindow("QCTaskManagerMain", null);
            if (window != IntPtr.Zero && IsWindowVisible(window)) {
                if (shown == 0) shown = watch.Elapsed.TotalMilliseconds;
                var list = GetDlgItem(window, 101);
                if (list != IntPtr.Zero && (int)SendMessage(list, 0x1004, IntPtr.Zero, IntPtr.Zero) >= 5) return new[] { shown, watch.Elapsed.TotalMilliseconds };
            }
            Thread.Yield();
        }
        throw new Exception("App không hiện danh sách");
    }
}
"@
$folder = Join-Path $env:RUNNER_TEMP "ban-truoc"
New-Item $folder -ItemType Directory | Out-Null
# Lúc đang phát hành, bản mới nhất chính là bản này và chưa có file, nên tìm bản gần nhất khác số và đã có file.
$own = "v$((Get-Item $Exe).VersionInfo.FileVersion)"
$headers = @{ "User-Agent" = "so-voi-ban-truoc" }
if ($env:GH_TOKEN) { $headers.Authorization = "Bearer $env:GH_TOKEN" }
$releases = Invoke-RestMethod "https://api.github.com/repos/$env:GITHUB_REPOSITORY/releases" -Headers $headers
$last = $releases | Where-Object { $_.tag_name -ne $own -and $_.assets.name -contains "QCTaskManager.zip" } | Select-Object -First 1
if (-not $last) { throw "Không thấy bản đã phát hành nào để so" }
$from = "https://github.com/$env:GITHUB_REPOSITORY/releases/download/$($last.tag_name)"
foreach ($name in "QCTaskManager.zip", "SHA256SUMS.txt") { Save-File "$from/$name" "$folder\$name" }
$hash = (Get-FileHash "$folder\QCTaskManager.zip").Hash
if (-not (Select-String -Path "$folder\SHA256SUMS.txt" -Pattern "^$hash" -Quiet)) { throw "Bản tải về không khớp SHA256SUMS.txt" }
Expand-Archive "$folder\QCTaskManager.zip" "$folder\goi"
$builds = [ordered]@{ Cu = "$folder\goi\qctaskmanager.exe"; Moi = (Resolve-Path $Exe).Path }
$results = @{}
function Add-Result($Kind, $Build, $Value) {
    if (-not $results["$Kind $Build"]) { $results["$Kind $Build"] = New-Object Collections.ArrayList }
    $null = $results["$Kind $Build"].Add([double]$Value)
}
function Open-Build($Build) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $app = Start-Process $builds[$Build] -PassThru
    $null = $app.Handle
    [pscustomobject]@{ App = $app; Times = [So]::Wait($watch) }
}
function Close-Build($App) {
    $App.Refresh(); $null = $App.CloseMainWindow()
    if (-not $App.WaitForExit(5000)) { $App.Kill(); throw "App không đóng khi bấm X" }
}
foreach ($round in 0..$Opens) {
    # Đổi thứ tự mỗi lượt; lượt 0 chỉ để làm nóng.
    foreach ($build in $(if ($round % 2) { "Cu", "Moi" } else { "Moi", "Cu" })) {
        $opened = Open-Build $build
        Start-Sleep -Milliseconds 300
        Close-Build $opened.App
        if ($round) { Add-Result "Hiện cửa sổ (ms)" $build $opened.Times[0]; Add-Result "Có danh sách (ms)" $build $opened.Times[1] }
    }
}
foreach ($round in 1..$Rounds) {
    foreach ($build in $(if ($round % 2) { "Cu", "Moi" } else { "Moi", "Cu" })) {
        $app = (Open-Build $build).App
        Start-Sleep -Seconds 3
        $before = [So]::Cycles($app.Handle)
        Start-Sleep -Seconds $Seconds
        Add-Result "CPU (triệu chu kỳ mỗi giây)" $build (([So]::Cycles($app.Handle) - $before) / 1e6 / $Seconds)
        $memory = Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$($app.Id)"
        Add-Result "RAM riêng (MB)" $build ($memory.WorkingSetPrivate / 1MB)
        Close-Build $app
    }
}
function Get-Middle($Values) { $sorted = @($Values | Sort-Object); ($sorted[[math]::Floor(($sorted.Count - 1) / 2)] + $sorted[[math]::Ceiling(($sorted.Count - 1) / 2)]) / 2 }
Write-Host "Bản cũ $((Get-Item $builds.Cu).VersionInfo.FileVersion), bản mới $((Get-Item $builds.Moi).VersionInfo.FileVersion)"
foreach ($kind in "Hiện cửa sổ (ms)", "Có danh sách (ms)", "RAM riêng (MB)", "CPU (triệu chu kỳ mỗi giây)") {
    $old, $new = (Get-Middle $results["$kind Cu"]), (Get-Middle $results["$kind Moi"])
    Write-Host ("{0}: {1:n2} thành {2:n2} ({3:+0.0;-0.0}%)" -f $kind, $old, $new, (($new / $old - 1) * 100))
}
