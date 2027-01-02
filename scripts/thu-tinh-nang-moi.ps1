# Thử tab Kết nối mạng, tab File bị giữ, sức khỏe ổ đĩa và báo rò rỉ, với app do chính script này mở.
# -Cham là bản gỡ lỗi, vì chỉ bản đó cho rút ngắn một giờ theo dõi rò rỉ. Chỉ dùng trên máy ảo GitHub.
param(
    [string]$Exe = "target\x86_64-pc-windows-msvc\release\qctaskmanager.exe",
    [string]$Cham = "target\x86_64-pc-windows-msvc\debug\qctaskmanager.exe"
)
$ErrorActionPreference = "Stop"
if (-not $env:GITHUB_ACTIONS) { throw "Chỉ chạy trên GitHub Actions" }
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class Moi {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, IntPtr b);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, string b);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, StringBuilder b);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint message, IntPtr a, IntPtr b);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string kind, string title);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr w, int id);
    [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr w);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr w, int command);
    [DllImport("kernel32.dll")] static extern IntPtr GlobalAlloc(uint flags, UIntPtr size);
    [DllImport("kernel32.dll")] static extern IntPtr GlobalLock(IntPtr memory);
    [DllImport("kernel32.dll")] static extern bool GlobalUnlock(IntPtr memory);
    public static string Text(IntPtr w) { var b = new StringBuilder(1000); SendMessage(w, 0xD, (IntPtr)1000, b); return b.ToString(); }
    // Thả file vào cửa sổ: DROPFILES dài 20 byte, rồi tới các đường dẫn.
    public static bool Drop(IntPtr w, string path) {
        var text = Encoding.Unicode.GetBytes(path + "\0\0");
        var memory = GlobalAlloc(0x42, (UIntPtr)(20 + text.Length)); // GHND
        var place = GlobalLock(memory);
        Marshal.WriteInt32(place, 0, 20); Marshal.WriteInt32(place, 16, 1);
        Marshal.Copy(text, 0, place + 20, text.Length);
        GlobalUnlock(memory);
        return PostMessage(w, 0x233, memory, IntPtr.Zero); // WM_DROPFILES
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
$settings = "HKCU:\Software\QCTaskManager"
$app = $null
function Open-Own($Path) {
    $script:app = Start-Process (Resolve-Path $Path).Path -PassThru
    $null = $app.Handle
    $null = Wait-For 10 { $app.Refresh(); $app.MainWindowHandle -ne $none }
    $script:window = $app.MainWindowHandle
    Start-Sleep -Seconds 2
}
function Close-Own { $null = $app.CloseMainWindow(); if (-not $app.WaitForExit(10000)) { throw "App không thoát" } }
function Item($Id) { [Moi]::GetDlgItem($window, $Id) }
function Count($Id) { [int][Moi]::SendMessage((Item $Id), 0x1004, $none, $none) } # LVM_GETITEMCOUNT
function Selected($Id) { [int][Moi]::SendMessage((Item $Id), 0x100C, [IntPtr](-1), [IntPtr]2) } # LVM_GETNEXTITEM, LVNI_SELECTED
function Status { [Moi]::Text((Item 103)) }
function Button { "'$([Moi]::Text((Item 105)))' $(if ([Moi]::IsWindowEnabled((Item 105))) { 'bật' } else { 'tắt' })" }
# Gửi vào hàng đợi, vì lệnh mở hộp thoại chỉ xong khi hộp thoại đóng.
function Command($Id) { $null = [Moi]::PostMessage($window, 0x111, [IntPtr]$Id, $none) }
# Chỉ đổi dòng đang chọn thì app không biết, nên phải gửi kèm LBN_SELCHANGE như khi người dùng bấm.
function Show-Tab($Index) {
    $null = [Moi]::SendMessage((Item 104), 0x186, [IntPtr]$Index, $none) # LB_SETCURSEL
    $null = [Moi]::SendMessage($window, 0x111, [IntPtr]0x10068, (Item 104))
}
function Current-Tab { [int][Moi]::SendMessage((Item 104), 0x188, $none, $none) } # LB_GETCURSEL
function Find-Text($Text) { $null = [Moi]::SendMessage((Item 102), 0xC, $none, $Text) } # WM_SETTEXT
function Select-First($Id) { foreach ($key in 0x24, 0x28, 0x26) { $null = [Moi]::SendMessage((Item $Id), 0x100, [IntPtr]$key, $none) } } # Home, xuống, lên
function Answer($Agree) {
    $found = Wait-For 5 { [Moi]::FindWindow("#32770", "QCTaskManager") -ne $none }
    Start-Sleep -Milliseconds 300
    $null = [Moi]::PostMessage([Moi]::FindWindow("#32770", "QCTaskManager"), 0x466, [IntPtr]$(if ($Agree) { 100 } else { 2 }), $none) # TDM_CLICK_BUTTON
    $null = Wait-For 5 { [Moi]::FindWindow("#32770", "QCTaskManager") -eq $none }
    $found
}
function Start-Helper($Code) {
    Start-Process powershell -ArgumentList "-NoProfile", "-EncodedCommand", ([Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($Code))) -PassThru -WindowStyle Hidden
}

# TAM-ANH
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Anh { public struct Rect { public int L, T, R, B; }
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out Rect r);
[DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr w, IntPtr dc, uint f); }
"@
function Picture($Name) {
    Start-Sleep 1
    $r = New-Object Anh+Rect; $null = [Anh]::GetWindowRect($window, [ref]$r)
    $image = New-Object Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
    $canvas = [Drawing.Graphics]::FromImage($image)
    $dc = $canvas.GetHdc(); $null = [Anh]::PrintWindow($window, $dc, 2); $canvas.ReleaseHdc($dc)
    $stream = New-Object IO.MemoryStream; $image.Save($stream, [Drawing.Imaging.ImageFormat]::Png)
    Write-Host "ANH $Name $([Convert]::ToBase64String($stream.ToArray()))"
}
if (Test-Path $settings) { Remove-Item $settings -Recurse }
$folder = Join-Path $env:RUNNER_TEMP "thu-giu-file"
New-Item $folder -ItemType Directory -Force | Out-Null
$file = Join-Path $folder "bị giữ.txt"
$free = Join-Path $folder "không ai giữ.txt"
Set-Content $file "a"; Set-Content $free "b"
$server = New-Object Net.Sockets.TcpListener ([Net.IPAddress]::Loopback), 0
$client = New-Object Net.Sockets.TcpClient
$holder = $null; $leaker = $null
try {
    Open-Own $Exe
    Write-Host "--- Kết nối mạng"
    $server.Start()
    $client.Connect("127.0.0.1", $server.LocalEndpoint.Port)
    $held = $server.AcceptTcpClient()
    Show-Tab 6
    $null = Wait-For 10 { (Count 112) -ge 5 }
    Assert "Có danh sách kết nối" ((Count 112) -ge 5 -and (Status) -match "^\d+ kết nối, \d+ cổng đang mở$") "$(Count 112) dòng, '$(Status)'"
    Picture "ketnoi" # TAM-ANH
    Assert "Chưa chọn thì nút khóa" ((Button) -eq "'Ngắt kết nối' tắt") (Button)
    Find-Text "127.0.0.1:$($client.Client.LocalEndPoint.Port)"
    $null = Wait-For 5 { (Count 112) -eq 2 }
    Assert "Thấy hai đầu của kết nối mẫu" ((Count 112) -eq 2) "$(Count 112) dòng"
    Select-First 112
    Assert "Ngắt được kết nối đang nối" ((Button) -eq "'Ngắt kết nối' bật") (Button)
    Command 105
    $isAsked = Answer $false
    Start-Sleep 1
    Assert "Bấm Hủy thì không ngắt" ($isAsked -and $client.Connected -and (Count 112) -eq 2) "$(Count 112) dòng"
    Command 105
    $null = Answer $true
    Assert "Ngắt thì kết nối mất khỏi danh sách" (Wait-For 10 { (Count 112) -eq 0 }) "$(Count 112) dòng, '$(Status)'"
    $client.ReceiveTimeout = 5000
    $isCut = try { $client.GetStream().ReadByte() -eq -1 } catch { "$_" -notlike "*time*" }
    Assert "App mẫu thật sự bị ngắt" $isCut ""
    Find-Text ":$($server.LocalEndpoint.Port)"
    $null = Wait-For 5 { (Count 112) -eq 1 }
    Select-First 112
    Assert "Cổng đang chờ thì khóa nút và nói lý do" ((Count 112) -eq 1 -and (Button) -eq "'Ngắt kết nối' tắt" -and (Status) -like "Windows chỉ cho*") "$(Button), '$(Status)'"
    Find-Text ""

    Write-Host "--- File bị giữ"
    Show-Tab 7
    Start-Sleep 1
    Picture "file-trong" # TAM-ANH
    Assert "Chưa chọn file" ((Status) -eq "Chưa chọn file nào" -and (Button) -eq "'Chọn file...' bật") "'$(Status)', $(Button)"
    $holder = Start-Helper "`$f = [IO.File]::Open('$file', 'Open', 'ReadWrite', 'None'); [Threading.Thread]::Sleep(120000)"
    $null = Wait-For 20 { try { [IO.File]::Open($file, "Open", "Read", "ReadWrite").Close(); $false } catch { $true } }
    Show-Tab 0
    $null = [Moi]::Drop($window, $file)
    # Trình diệt virus có thể cũng đang mở file vừa tạo, nên có lúc có hơn một app.
    $isFound = Wait-For 10 { (Status) -like "* app đang giữ bị giữ.txt" }
    Assert "Thả file vào tab khác vẫn tìm ra" ($isFound -and (Current-Tab) -eq 7 -and (Count 113) -ge 1) "tab $(Current-Tab), $(Count 113) dòng, '$(Status)'"
    Find-Text "$($holder.Id)"
    Assert "Đúng app đang giữ" ((Count 113) -eq 1) "$(Count 113) dòng có PID $($holder.Id)"
    Find-Text ""
    $null = [Moi]::Drop($window, $free)
    Assert "File không ai giữ" (Wait-For 10 { (Status) -eq "Không thấy app nào đang giữ không ai giữ.txt" -and (Count 113) -eq 0 }) "'$(Status)'"
    $null = [Moi]::Drop($window, $folder)
    Assert "Thả cả thư mục" (Wait-For 10 { (Status) -like "* app đang giữ thu-giu-file, đã xem 2 file" }) "'$(Status)'"
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $null = [Moi]::Drop($window, "$env:windir\System32")
    $isDone = Wait-For 30 { (Status) -like "*chưa xem được hết" }
    Assert "Thư mục rất lớn thì dừng và nói rõ" $isDone "$([math]::Round($watch.Elapsed.TotalSeconds, 1)) giây, '$(Status)'"
    $null = [Moi]::Drop($window, $file)
    $null = Wait-For 10 { (Status) -like "* app đang giữ bị giữ.txt" }
    Find-Text "$($holder.Id)"
    Select-First 113
    Picture "file" # TAM-ANH
    Assert "Chọn app thì nút thành Đóng app" ((Button) -eq "'Đóng app' bật") (Button)
    Command 105
    $isAsked = Answer $true
    Assert "Đóng app đang giữ" ($isAsked -and $holder.WaitForExit(10000)) "'$(Status)'"
    Assert "Đóng xong thì tự tìm lại" (Wait-For 10 { (Count 113) -eq 0 -and (Button) -eq "'Chọn file...' bật" }) "$(Count 113) dòng, $(Button)"

    Write-Host "--- Sức khỏe ổ đĩa"
    Show-Tab 1
    Start-Sleep 3
    $pane = Item 106
    $texts = foreach ($step in 1..4) {
        $null = [Moi]::SendMessage($pane, 0x100, [IntPtr]0x28, $none) # Phím xuống
        Start-Sleep -Milliseconds 1500
        [Moi]::Text($pane)
        Picture "o-$step" # TAM-ANH
    }
    $disk = $texts | Where-Object { $_ -like "*Sức khỏe ổ*" } | Select-Object -First 1
    # Ổ của máy ảo thường không trả lời; điều cần thấy là có dòng này và không bịa ra số 0.
    Assert "Mục ổ đĩa có dòng sức khỏe" ([bool]$disk) "'$disk'"
    Assert "Không bịa số khi ổ không trả lời" ($disk -notlike "*Ổ không cho đọc*" -or $disk -notlike "*Tuổi thọ*") ""
    Close-Own
    Assert "Bấm X thì thoát hẳn" ($app.ExitCode -eq 0) "mã thoát $($app.ExitCode)"

    Write-Host "--- Báo rò rỉ"
    $env:QCTM_THU_RO_RI = "500" # Mỗi mẫu cách nhau nửa giây, nên một giờ thành 30 giây.
    $leaker = Start-Helper '$list = New-Object Collections.ArrayList; while ($true) { foreach ($i in 1..10) { $null = $list.Add((New-Object Threading.ManualResetEvent $false)) }; [Threading.Thread]::Sleep(50) }'
    Start-Sleep 2
    Open-Own $Cham
    $null = [Moi]::ShowWindow($window, 6) # SW_MINIMIZE
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $isFound = Wait-For 60 { (Status) -like "*có dấu hiệu rò rỉ: số handle*" }
    $seconds = [math]::Round($watch.Elapsed.TotalSeconds)
    Assert "Thấy app rò rỉ cả khi đang thu nhỏ" ($isFound -and (Status) -like "powershell.exe*" -and $seconds -ge 20) "$seconds giây, '$(Status)'"
    $null = [Moi]::ShowWindow($window, 9) # SW_RESTORE
    Start-Sleep 1
    Show-Tab 5
    Start-Sleep 1
    Picture "rori" # TAM-ANH
    Assert "Tab khác cũng thấy câu báo" ((Status) -like "*có dấu hiệu rò rỉ*") "'$(Status)'"
    Command 103
    Assert "Bấm câu báo thì tới app đó" (Wait-For 10 { (Current-Tab) -eq 0 -and (Selected 101) -ge 0 }) "tab $(Current-Tab), dòng $(Selected 101)"
    Picture "rori-app" # TAM-ANH
    $leaker.Kill()
    Assert "App đóng thì thôi báo" (Wait-For 10 { (Status) -notlike "*powershell.exe có dấu hiệu rò rỉ*" }) "'$(Status)'"
    Close-Own
} finally {
    $env:QCTM_THU_RO_RI = $null
    $client.Close(); $server.Stop()
    foreach ($process in $holder, $leaker, $app) { if ($process -and -not $process.HasExited) { $process.Kill() } }
    Remove-Item $folder -Recurse -Force
    if (Test-Path $settings) { Remove-Item $settings -Recurse }
}
if ($failures.Count) { throw "$($failures.Count) mục lỗi: $($failures -join '; ')" }
exit 0
