# Thử app khi Explorer đã tắt và QCsearch làm giao diện. Chỉ dùng trên máy ảo GitHub, bằng Windows PowerShell.
# qcbar.exe, qcshell.exe ở đây là chương trình giả, chỉ theo đúng các lệnh và cách canh đã thống nhất.
param([string]$Exe = "target\x86_64-pc-windows-msvc\release\qctaskmanager.exe", [string]$NewQcfile = "qcfile-nguon\target\x86_64-pc-windows-msvc\release\qcfile.exe")
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
if (-not $env:GITHUB_ACTIONS) { throw "Chỉ chạy trên GitHub Actions" }
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class Ui {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, IntPtr b);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, string b);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, StringBuilder b);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint message, IntPtr a, IntPtr b);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr w, int id);
    [DllImport("user32.dll")] public static extern IntPtr GetShellWindow();
    [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr w);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string name, string title);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetMenuString(IntPtr menu, uint id, StringBuilder text, int size, uint flags);
    [DllImport("user32.dll")] static extern uint GetMenuState(IntPtr menu, uint id, uint flags);
    public static string Text(IntPtr w) { var b = new StringBuilder(500); SendMessage(w, 0xD, (IntPtr)500, b); return b.ToString(); }
    public static IntPtr Child(IntPtr parent, string name) { return FindWindowEx(parent, IntPtr.Zero, name, null); }
    public static IntPtr Shown(uint owner, string name) {
        for (IntPtr w = IntPtr.Zero; (w = FindWindowEx(IntPtr.Zero, w, name, null)) != IntPtr.Zero;) {
            uint pid; GetWindowThreadProcessId(w, out pid);
            if ((owner == 0 || pid == owner) && IsWindowVisible(w)) return w;
        }
        return IntPtr.Zero;
    }
    // Chữ của một mục trong thực đơn đang mở, kèm dấu cho biết mục bị khóa.
    public static string Item(IntPtr popup, uint id) {
        IntPtr menu = SendMessage(popup, 0x1E1, IntPtr.Zero, IntPtr.Zero); // MN_GETHMENU
        var b = new StringBuilder(200); GetMenuString(menu, id, b, 200, 0);
        return b + ((GetMenuState(menu, id, 0) & 3) != 0 ? " (khóa)" : "");
    }
}
"@
$failures = New-Object Collections.ArrayList
function Assert($Name, $Pass, $Detail) {
    Write-Host "$(if ($Pass) { 'ĐẠT' } else { 'LỖI' })  $Name`: $Detail"
    if (-not $Pass) { $null = $failures.Add($Name) }
}
function Wait-For($Seconds, $Test) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.Elapsed.TotalSeconds -lt $Seconds) {
        if (& $Test) { return $true }
        Start-Sleep -Milliseconds 100
    }
    $false
}
$none = [IntPtr]::Zero
$path = (Resolve-Path $Exe).Path
$root = Join-Path $env:RUNNER_TEMP "thu-khong-explorer"
$folder = "$env:ProgramFiles\QCsearch"
if ((Test-Path $root) -or (Test-Path $folder)) { throw "Thư mục thử đã có sẵn" }
New-Item $root, $folder -ItemType Directory | Out-Null
$log = Join-Path $root "nhat-ky.txt"
$hold = Join-Path $root "khong-mo-lai"

# ----- Chương trình giả -----
$common = @"
using System; using System.Diagnostics; using System.IO; using System.Threading;
static class Log { public static void Add(string text) {
    for (int i = 0; i < 50; i++) { try { File.AppendAllText(@"$log", text + "\r\n"); return; } catch (IOException) { Thread.Sleep(20); } } } }
"@
Add-Type -OutputAssembly "$folder\qcbar.exe" -OutputType WindowsApplication -TypeDefinition ($common + @"
static class Bar { static void Main(string[] a) {
    var stop = new EventWaitHandle(false, EventResetMode.AutoReset, "qctm-thu-dong");
    string command = a.Length > 0 ? a[0] : "";
    if (command == "--dong") { Log.Add("lenh --dong"); stop.Set(); Thread.Sleep(1500); return; }
    Log.Add("thanh mo " + command); stop.WaitOne(); Thread.Sleep(300); Log.Add("thanh tat em");
} }
"@)
Add-Type -OutputAssembly "$folder\qcshell.exe" -OutputType WindowsApplication -TypeDefinition ($common + @"
static class Shell { static void Main() {
    while (true) {
        if (File.Exists(@"$hold")) { Thread.Sleep(100); continue; }
        Process.Start(@"$folder\qcbar.exe").WaitForExit(); Log.Add("qcshell thay thanh tat"); Thread.Sleep(500);
    }
} }
"@)
$fake = Join-Path $root "qcfile-moi\qcfile.exe"
New-Item (Split-Path $fake) -ItemType Directory | Out-Null
Add-Type -OutputAssembly $fake -OutputType WindowsApplication -TypeDefinition ($common.Replace("static class Log", "[assembly: System.Reflection.AssemblyFileVersion(`"1.11.0.0`")] static class Log") + @"
static class Files { static void Main(string[] a) { Log.Add("qcfile " + string.Join("|", a)); } }
"@)
function Log-Text { if (Test-Path $log) { (Get-Content $log -Encoding UTF8) -join "; " } else { "" } }
function Bars { @(Get-Process qcbar -ErrorAction SilentlyContinue) }
# Lệnh khởi động lại chỉ mở khi thanh đã chạy đủ 30 giây.
function Wait-Rested { $null = Wait-For 45 { $bars = Bars; $bars.Count -eq 1 -and ((Get-Date) - $bars[0].StartTime).TotalSeconds -gt 31 } }
# PowerShell 5.1 coi chữ ở stderr của chương trình là lỗi, nên gọi qua cmd.
function Run-Test($Name) {
    $lines = cmd /c "cargo test --locked --target x86_64-pc-windows-msvc $Name -- --ignored --nocapture 2>&1"
    $code = $LASTEXITCODE
    $lines | Select-String "^Thanh|^QCfile|panicked|assert|left:|right:|test result" | ForEach-Object { Write-Host "    $_" }
    $code -eq 0 -and ($lines -match "1 passed")
}

# ----- QCTaskManager -----
function Open-App {
    $script:app = Start-Process $path -PassThru
    $null = $app.Handle
    $null = Wait-For 10 { ($script:window = [Ui]::Shown($app.Id, "QCTaskManagerMain")) -ne $none }
    $null = Wait-For 10 { [Ui]::GetDlgItem($window, 111) -ne $none }
    $script:list = [Ui]::GetDlgItem($window, 101)
    $script:search = [Ui]::GetDlgItem($window, 102)
    $script:status = [Ui]::GetDlgItem($window, 103)
    $script:button = [Ui]::GetDlgItem($window, 105)
}
function Close-App { $null = $app.CloseMainWindow(); if (-not $app.WaitForExit(8000)) { throw "App không thoát" } }
function Restart-Item {
    $null = [Ui]::PostMessage($window, 0x111, [IntPtr]120, $none)
    $null = Wait-For 5 { ($script:popup = [Ui]::Shown($app.Id, "#32768")) -ne $none }
    [Ui]::Item($popup, 208)
    $null = [Ui]::PostMessage($window, 0x1F, $none, $none) # WM_CANCELMODE
    $null = Wait-For 5 { [Ui]::Shown($app.Id, "#32768") -eq $none }
}
function Dialog { [Ui]::Shown($app.Id, "#32770") }
function Read-Dialog {
    if (-not (Wait-For 6 { (Dialog) -ne $none })) { return "không có hộp thoại" }
    Start-Sleep -Milliseconds 300
    $all = [Windows.Automation.AutomationElement]::FromHandle((Dialog)).FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition)
    ($all | ForEach-Object { $_.Current.Name } | Where-Object { $_ }) -join " | "
}
function Answer($Id) {
    $null = [Ui]::PostMessage((Dialog), 0x466, [IntPtr]$Id, $none) # TDM_CLICK_BUTTON
    $null = Wait-For 5 { (Dialog) -eq $none }
}
function Select-App($Name) {
    $null = Wait-For 10 {
        $null = [Ui]::SendMessage($search, 0xC, $none, "")
        $null = [Ui]::SendMessage($search, 0xC, $none, $Name)
        $null = [Ui]::SendMessage($list, 0x100, [IntPtr]0x24, $none) # Home
        $null = [Ui]::SendMessage($list, 0x100, [IntPtr]0x28, $none) # Mũi tên xuống
        Start-Sleep -Milliseconds 200
        [Ui]::IsWindowEnabled($button)
    }
}
function Click-Close { $null = [Ui]::PostMessage($window, 0x111, [IntPtr]105, $none) }

$winlogon = "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon"
$run = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
$classes = "HKCU:\Software\Classes\Directory\shell"
try {
    $shell = Start-Process "$folder\qcshell.exe" -PassThru
    $null = $shell.Handle
    $null = Wait-For 10 { (Bars).Count -eq 1 }
    Open-App
    $text = Restart-Item
    Assert "Còn Explorer: mục cũ giữ nguyên" ([Ui]::GetShellWindow() -ne $none -and $text -eq "Khởi động lại &Explorer...") $text

    # Như máy thật sau này: giao diện là qcshell, Windows không tự mở lại Explorer.
    Set-ItemProperty $winlogon -Name AutoRestartShell -Value 0
    Set-ItemProperty $winlogon -Name Shell -Value "$folder\qcshell.exe"
    Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force
    # Cửa sổ mất trước, tiến trình thoát hẳn sau một chút.
    $isGone = Wait-For 10 { [Ui]::GetShellWindow() -eq $none -and -not (Get-Process explorer -ErrorAction SilentlyContinue) }
    Assert "Explorer đã tắt" $isGone "còn $(@(Get-Process explorer -ErrorAction SilentlyContinue).Count) tiến trình"

    Wait-Rested
    $text = Restart-Item
    Assert "Mục đổi thành thanh QCsearch" ($text -eq "Khởi động lại &thanh QCsearch...") $text
    $null = [Ui]::PostMessage($window, 0x111, [IntPtr]208, $none)
    $text = Read-Dialog
    # Máy ảo GitHub luôn chạy bằng quyền quản trị, nên tới đây app phải từ chối.
    Assert "Có quyền quản trị thì không khởi động lại thanh" ($text -like "*Không khởi động lại thanh QCsearch*") $text
    $null = [Ui]::PostMessage((Dialog), 0x10, $none, $none)
    $null = Wait-For 5 { (Dialog) -eq $none }

    Assert "Khởi động lại thanh, qcshell tự mở lại" ((Run-Test "khoi_dong_lai_thanh_that") -and (Log-Text) -notlike "*--thay*") (Log-Text)
    $text = Restart-Item
    Assert "Thanh vừa mở lại thì mục bị khóa" ($text -eq "Khởi động lại &thanh QCsearch... (khóa)") $text
    $null = [Ui]::PostMessage($window, 0x111, [IntPtr]208, $none)
    Assert "Gọi thẳng lệnh cũng bị khóa" (Wait-For 3 { [Ui]::Text($status) -like "Vừa khởi động lại thanh QCsearch*" }) "$([Ui]::Text($status))"

    Wait-Rested
    Set-Content $log ""
    New-Item $hold -ItemType File | Out-Null
    Assert "qcshell không mở lại thì gọi --thay" ((Run-Test "khoi_dong_lai_thanh_that") -and (Log-Text) -like "*lenh --dong*thanh mo --thay*") (Log-Text)
    Remove-Item $hold
    $null = Wait-For 10 { (Bars).Count -eq 2 }
    Bars | Where-Object { (Get-CimInstance Win32_Process -Filter "ProcessId=$($_.Id)").CommandLine -like "*--thay*" } | Stop-Process -Force

    # Đóng hai chương trình này phải hỏi trước.
    Start-Sleep 2
    $bar = (Bars)[0]
    Select-App "qcbar"
    Click-Close
    $text = Read-Dialog
    Assert "Đóng qcbar: hỏi, nói mất thanh tác vụ" ($text -like "*Buộc đóng*mất thanh tác vụ*") $text
    Answer 2
    Start-Sleep 1
    Assert "Bấm Hủy thì thanh còn nguyên" (-not $bar.HasExited) "PID $($bar.Id)"
    Select-App "qcshell"
    Click-Close
    $text = Read-Dialog
    Assert "Đóng qcshell: hỏi, nói mất cả giao diện" ($text -like "*Buộc đóng*mất cả giao diện*") $text
    Answer 2
    Start-Sleep 1
    Assert "Bấm Hủy thì qcshell còn nguyên" (-not $shell.HasExited) "PID $($shell.Id)"
    Close-App

    # ----- Mở vị trí file -----
    $kho = Join-Path $root "Kho ảnh, 1"
    New-Item $kho -ItemType Directory | Out-Null
    $env:QCTM_FILE = Join-Path $kho "a, b.exe"
    Set-Content -LiteralPath $env:QCTM_FILE "x"
    New-Item $run -Force -ErrorAction SilentlyContinue | Out-Null
    Set-ItemProperty $run -Name QCfile -Value "`"$fake`" --canh"
    Set-Content $log ""
    $isDone = Run-Test "mo_vi_tri_that"
    $null = Wait-For 10 { (Log-Text) -like "*qcfile*" }
    Assert "QCfile có --chon: nhận đúng đường dẫn" ($isDone -and (Get-Content $log -Encoding UTF8) -contains "qcfile --chon|$env:QCTM_FILE") (Log-Text)

    # QCfile thật bản cuối chưa có --chon, được đặt làm app mở thư mục như "Thay Explorer.cmd" làm.
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    $real = Join-Path $root "qcfile-that\qcfile.exe"
    New-Item (Split-Path $real) -ItemType Directory | Out-Null
    foreach ($name in "qcfile.exe", "SHA256SUMS.txt") {
        Invoke-WebRequest "https://github.com/Gnouc123/QCfile/releases/download/v1.10.0/$name" -OutFile (Join-Path (Split-Path $real) $name) -UseBasicParsing
    }
    $hash = (Get-FileHash $real -Algorithm SHA256).Hash
    if (-not (Select-String -Path (Join-Path (Split-Path $real) "SHA256SUMS.txt") -Pattern "^$hash\s+qcfile\.exe" -Quiet)) { throw "qcfile.exe tải về không khớp SHA256SUMS.txt" }
    $version = (Get-Item $real).VersionInfo.FileVersion
    $env:QCFILE_DU_LIEU = Join-Path $root "du-lieu"
    New-Item $env:QCFILE_DU_LIEU -ItemType Directory | Out-Null
    Set-ItemProperty $run -Name QCfile -Value "`"$real`" --canh"
    New-Item "$classes\open\command" -Force | Out-Null
    Set-Item $classes -Value "open"
    Set-Item "$classes\open\command" -Value "`"$real`" --mo `"%1`""
    $isDone = Run-Test "mo_vi_tri_that"
    $isShown = Wait-For 15 { ($script:files = [Ui]::Shown(0, "QCfileWindow")) -ne $none }
    Start-Sleep 1
    Assert "QCfile $version`: mở được thư mục" ($isDone -and $isShown -and [Ui]::Text($files) -like "*Kho ảnh, 1*") "cửa sổ '$([Ui]::Text($files))'"
    Get-Process qcfile -ErrorAction SilentlyContinue | Stop-Process -Force

    # QCfile thật từ bản có --chon: phải chọn đúng một mục trong hai.
    $new = (Resolve-Path $NewQcfile).Path
    Set-Content -LiteralPath (Join-Path $kho "khác.txt") "y"
    Set-Item "$classes\open\command" -Value "`"$new`" --mo `"%1`""
    $isDone = Run-Test "mo_vi_tri_that"
    $null = Wait-For 15 { ($script:files = [Ui]::Shown(0, "QCfileWindow")) -ne $none }
    $bar = { [Ui]::Text([Ui]::Child($script:files, "msctls_statusbar32")) }
    $isChosen = Wait-For 10 { (& $bar) -like "2 mục, đang chọn 1*" }
    Assert "QCfile $((Get-Item $new).VersionInfo.FileVersion): mở và chọn sẵn file" ($isDone -and $isChosen -and [Ui]::Text($files) -like "*Kho ảnh, 1*") "cửa sổ '$([Ui]::Text($files))', '$(& $bar)'"
    Assert "Không có explorer.exe nào được mở" (-not (Get-Process explorer -ErrorAction SilentlyContinue)) ""
} finally {
    Get-Process qcfile, qcshell, qcbar, qctaskmanager -ErrorAction SilentlyContinue | Stop-Process -Force
    Remove-Item $classes -Recurse -ErrorAction SilentlyContinue
    Remove-ItemProperty $run -Name QCfile -ErrorAction SilentlyContinue
    Set-ItemProperty $winlogon -Name Shell -Value "explorer.exe"
    Set-ItemProperty $winlogon -Name AutoRestartShell -Value 1
    Start-Process explorer
}
if ($failures.Count) { throw "$($failures.Count) mục lỗi: $($failures -join '; ')" }
