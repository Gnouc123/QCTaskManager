# Thử đóng QCfile thật và mở app bằng --xem. Chỉ dùng trên máy ảo GitHub, chạy bằng Windows PowerShell.
param([string]$Exe = "target\x86_64-pc-windows-msvc\release\qctaskmanager.exe", [int]$FileMb = 2048)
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
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class Qc {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, IntPtr b);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, string b);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, StringBuilder b);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint message, IntPtr a, IntPtr b);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr w, int id);
    [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr w);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string name, string title);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool SetProp(IntPtr w, string name, IntPtr value);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr RemoveProp(IntPtr w, string name);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr GetProp(IntPtr w, string name);
    public static string Text(IntPtr w) { var b = new StringBuilder(500); SendMessage(w, 0xD, (IntPtr)500, b); return b.ToString(); }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr w, StringBuilder name, int size);
    // Mọi cửa sổ đang hiện của một tiến trình: tên lớp, tiêu đề, có bị khóa không.
    public static string Describe(uint owner) {
        var all = new StringBuilder();
        for (IntPtr w = IntPtr.Zero; (w = FindWindowEx(IntPtr.Zero, w, null, null)) != IntPtr.Zero;) {
            uint pid; GetWindowThreadProcessId(w, out pid);
            if (pid != owner || !IsWindowVisible(w)) continue;
            var name = new StringBuilder(256); GetClassName(w, name, 256);
            var child = new StringBuilder();
            for (IntPtr c = IntPtr.Zero; (c = FindWindowEx(w, c, null, null)) != IntPtr.Zero;) { var type = new StringBuilder(256); GetClassName(c, type, 256); child.Append(type + " "); }
            all.Append(w + " [" + child + "] " + name + " '" + Text(w) + "' " + (IsWindowEnabled(w) ? "mở; " : "bị khóa; "));
        }
        return all.ToString();
    }
    public static bool Exists(uint owner, string name) {
        for (IntPtr w = IntPtr.Zero; (w = FindWindowEx(IntPtr.Zero, w, name, null)) != IntPtr.Zero;) {
            uint pid; GetWindowThreadProcessId(w, out pid);
            if (pid == owner) return true;
        }
        return false;
    }
    // Cửa sổ đang hiện của một tiến trình, theo tên lớp.
    public static IntPtr Shown(uint owner, string name) {
        for (IntPtr w = IntPtr.Zero; (w = FindWindowEx(IntPtr.Zero, w, name, null)) != IntPtr.Zero;) {
            uint pid; GetWindowThreadProcessId(w, out pid);
            if (pid == owner && IsWindowVisible(w)) return w;
        }
        return IntPtr.Zero;
    }
}
"@
$failures = New-Object Collections.ArrayList
function Assert($Name, $Pass, $Detail) {
    Write-Host "$(if ($Pass) { 'ĐẠT' } else { 'LỖI' })  $Name`: $Detail"
    if ($Pass) { return }
    $null = $failures.Add($Name)
    # Hộp thoại còn sót làm các mục sau hỏng theo.
    if ($script:app -and (Dialog) -ne $none) { Answer 2 }
}
function Wait-For($Seconds, $Test) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.Elapsed.TotalSeconds -lt $Seconds) {
        if (& $Test) { return $true }
        Start-Sleep -Milliseconds 30
    }
    $false
}
$none = [IntPtr]::Zero
$path = (Resolve-Path $Exe).Path
$root = Join-Path $env:RUNNER_TEMP "thu-qcfile"
if (Test-Path $root) { throw "Thư mục thử đã có sẵn: $root" }
$source = Join-Path $root "nguon"
New-Item $source -ItemType Directory -Force | Out-Null
$opened = New-Object Collections.ArrayList
function Open($File, $Arguments) {
    $options = @{ FilePath = $File; PassThru = $true }
    if ($Arguments) { $options.ArgumentList = $Arguments }
    $process = Start-Process @options
    $null = $process.Handle
    $null = $opened.Add($process)
    $process
}

# ----- QCTaskManager -----
$enabled = { [Qc]::IsWindowEnabled($script:button) }
# Nút còn bật trong lúc app đang dựng cửa sổ, nên phải xem cả dòng đang chọn.
$chosen = { [int][Qc]::SendMessage($script:list, 0x1032, $none, $none) -eq 1 -and (& $enabled) } # LVM_GETSELECTEDCOUNT
function Status { [Qc]::Text($script:status) }
function Dialog { [Qc]::Shown($script:app.Id, "#32770") }
function Find-Controls {
    $null = Wait-For 10 { ($script:window = [Qc]::Shown($script:app.Id, "QCTaskManagerMain")) -ne $none }
    # Khung hiện trước, các nút được tạo sau; nút này được tạo cuối cùng.
    $null = Wait-For 10 { [Qc]::GetDlgItem($window, 111) -ne $none }
    $script:list = [Qc]::GetDlgItem($window, 101)
    $script:search = [Qc]::GetDlgItem($window, 102)
    $script:status = [Qc]::GetDlgItem($window, 103)
    $script:button = [Qc]::GetDlgItem($window, 105)
}
function Select-App($Name) {
    $null = Wait-For 10 {
        $null = [Qc]::SendMessage($search, 0xC, $none, "")
        $null = [Qc]::SendMessage($search, 0xC, $none, $Name)
        $null = [Qc]::SendMessage($list, 0x100, [IntPtr]0x24, $none) # Home
        $null = [Qc]::SendMessage($list, 0x100, [IntPtr]0x28, $none) # Mũi tên xuống
        Start-Sleep -Milliseconds 200
        & $enabled
    }
}
function Click-Close { $null = [Qc]::PostMessage($window, 0x111, [IntPtr]105, $none) }
function Wait-Dialog($Seconds) { $null = Wait-For $Seconds { (Dialog) -ne $none }; Dialog }
function Answer($Id) {
    $null = [Qc]::PostMessage((Dialog), 0x466, [IntPtr]$Id, $none) # TDM_CLICK_BUTTON
    $null = Wait-For 5 { (Dialog) -eq $none }
}
function Read-Dialog($Dialog) {
    if ($Dialog -eq $none) { return "không có hộp thoại" }
    $all = [Windows.Automation.AutomationElement]::FromHandle($Dialog).FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition)
    ($all | ForEach-Object { $_.Current.Name } | Where-Object { $_ }) -join " | "
}

# ----- QCfile -----
function Get-Qcfile($Tag) {
    $label = if ($Tag) { $Tag } else { "moi-nhat" }
    if (-not $Tag) {
        # Lúc QCfile đang phát hành, bản mới nhất chưa có file: lấy bản gần nhất đã có.
        $headers = @{ "User-Agent" = "thu-qcfile" }
        if ($env:GH_TOKEN) { $headers.Authorization = "Bearer $env:GH_TOKEN" }
        $releases = Invoke-RestMethod "https://api.github.com/repos/Gnouc123/QCfile/releases" -Headers $headers
        $Tag = ($releases | Where-Object { -not $_.prerelease -and $_.assets.name -contains "qcfile.exe" -and $_.assets.name -contains "SHA256SUMS.txt" } | Select-Object -First 1).tag_name
        if (-not $Tag) { throw "Không thấy bản QCfile nào để thử" }
    }
    $from = "https://github.com/Gnouc123/QCfile/releases/download/$Tag"
    $folder = Join-Path $root "ban-$label"
    New-Item $folder -ItemType Directory | Out-Null
    foreach ($name in "qcfile.exe", "SHA256SUMS.txt") { Save-File "$from/$name" (Join-Path $folder $name) }
    $file = Join-Path $folder "qcfile.exe"
    $hash = (Get-FileHash $file -Algorithm SHA256).Hash
    if (-not (Select-String -Path (Join-Path $folder "SHA256SUMS.txt") -Pattern "^$hash\s+qcfile\.exe" -Quiet)) { throw "qcfile.exe tải về không khớp SHA256SUMS.txt" }
    [pscustomobject]@{ File = $file; Hash = $hash; Version = (Get-Item $file).VersionInfo.FileVersion }
}
$hasMain = { [Qc]::Exists($script:qcfile.Id, "QCfileWindow") }
function Open-Qcfile($File, $Folder) {
    # Dữ liệu mới cho mỗi lần mở: lần trước thoát với mã lỗi thì QCfile mở lên sẽ hỏi về việc dở dang.
    $env:QCFILE_DU_LIEU = Join-Path $root "du-lieu-$([guid]::NewGuid())"
    New-Item $env:QCFILE_DU_LIEU -ItemType Directory | Out-Null
    "che-do-thu=khong`r`ncua-so=0 0 900 600`r`n" | Set-Content (Join-Path $env:QCFILE_DU_LIEU "cai-dat.txt") -NoNewline -Encoding utf8
    $script:qcfile = Open $File "`"$Folder`""
    if (-not (Wait-For 15 { ($script:main = [Qc]::Shown($script:qcfile.Id, "QCfileWindow")) -ne $none })) { throw "QCfile không hiện cửa sổ" }
    Start-Sleep -Milliseconds 1500 # Danh sách làm mới mỗi giây.
}

function Test-Qcfile($Build) {
    $name = "QCfile $($Build.Version)"
    $target = Join-Path $root "dich-$($Build.Version)"
    New-Item $target -ItemType Directory | Out-Null
    $watcher = Open $Build.File "--canh"
    $hasWatcher = Wait-For 10 { [Qc]::FindWindowEx([IntPtr]-3, $none, "QCfileCanh", [NullString]::Value) -ne $none }
    Assert "$name`: có phần chạy nền" $hasWatcher "--canh đang chạy: $(-not $watcher.HasExited)"

    Open-Qcfile $Build.File $target
    Select-App "qcfile"
    Click-Close
    $null = Wait-For 8 { (Status) -like "Đã đóng*" -or (Dialog) -ne $none }
    Assert "$name`: đóng lúc rảnh" ((Status) -like "Đã đóng*" -and $qcfile.WaitForExit(1000) -and -not $watcher.HasExited) "'$(Status)', mã thoát $($qcfile.ExitCode), --canh còn: $(-not $watcher.HasExited)"

    # Đặt cờ của QCfile 1.8.0 lên cửa sổ đang rảnh để thử hộp hỏi.
    Open-Qcfile $Build.File $target
    Select-App "qcfile"
    $null = [Qc]::SetProp($main, "QCfileDangLam", [IntPtr]1)
    Click-Close
    $text = Read-Dialog (Wait-Dialog 5)
    Assert "$name`: có cờ thì hỏi trước" ($text -like "*QCfile đang làm dở việc với file*" -and $text -like "*Làm xong rồi đóng*") $text
    Answer 2
    Start-Sleep -Milliseconds 500
    Assert "$name`: bấm Hủy thì không đóng" (-not $qcfile.HasExited -and [Qc]::IsWindowVisible($main)) "cửa sổ còn: $([Qc]::IsWindowVisible($main))"
    Click-Close
    $null = Wait-Dialog 5
    $null = [Qc]::RemoveProp($main, "QCfileDangLam")
    Answer 100
    $null = Wait-For 8 { (Status) -like "Đã đóng*" }
    Assert "$name`: bấm Làm xong rồi đóng" ((Status) -like "Đã đóng*" -and $qcfile.WaitForExit(1000)) "'$(Status)'"

    # Mã thoát khi bấm X của chính QCfile lúc đang chép, để so: QCfile 1.7.0 tự thoát với mã lỗi dù chép đủ.
    Open-Qcfile $Build.File $target
    Set-Clipboard -LiteralPath $small
    $null = [Qc]::PostMessage($main, 0x111, [IntPtr]119, $none) # Lệnh Dán của QCfile
    $null = Wait-For 10 { @(Get-ChildItem $target -Force).Count -gt 0 }
    $null = [Qc]::PostMessage($main, 0x10, $none, $none) # WM_CLOSE
    $wasBusy = -not $qcfile.WaitForExit(500)
    if (-not $wasBusy -or -not $qcfile.WaitForExit(60000)) { throw "Không đóng thử được QCfile lúc đang chép" }
    $expected = $qcfile.ExitCode
    Write-Host "Bấm X của QCfile lúc đang chép: mã thoát $expected"
    Get-ChildItem $target -Force | Remove-Item

    # Chép file lớn rồi đóng giữa chừng. Ổ đĩa của máy ảo có lúc nghẽn tới mười giây, làm việc chép xong
    # trước khi lệnh đóng tới nơi. Khi đó QCfile đóng lúc rảnh (file đủ, mã thoát 0), chưa thử được gì: làm lại.
    foreach ($try in 1..3) {
        Open-Qcfile $Build.File $target
        Select-App "qcfile"
        Set-Clipboard -LiteralPath $big
        $null = [Qc]::PostMessage($main, 0x111, [IntPtr]119, $none)
        Assert "$name`: bắt đầu chép" (Wait-For 10 { @(Get-ChildItem $target -Force).Count -gt 0 }) "$(Get-ChildItem $target -Force)"
        $hasFlag = [Qc]::GetProp($main, "QCfileDangLam") -ne $none
        Click-Close
        if ($hasFlag) {
            # Đọc chữ trong hộp thoại có khi mất vài giây, đủ để chép xong. Chữ đã thử ở mục có cờ phía trên.
            $isAsked = (Wait-Dialog 5) -ne $none
            Answer 100
            Assert "$name`: tự báo đang làm dở" $isAsked "có hỏi: $isAsked"
        }
        $watch = [Diagnostics.Stopwatch]::StartNew()
        # Chép lâu thì Windows hiện hộp tiến độ riêng; app vẫn phải báo đúng.
        $null = Wait-For 15 { (Status) -like "QCfile đang làm nốt*" -or (Status) -like "Đã đóng*" -or (Dialog) -ne $none }
        $isTooLate = (Status) -like "Đã đóng*" -and $qcfile.WaitForExit(1000) -and $qcfile.ExitCode -eq 0 -and (Get-Item (Join-Path $target "lon.bin") -Force).Length -eq (Get-Item $big).Length
        if (-not $isTooLate -or $try -eq 3) { break }
        Write-Host "Chép xong trước khi kịp đóng, làm lại lần $($try + 1)"
        Get-ChildItem $target -Force | Remove-Item
    }
    $isBusy = -not $qcfile.HasExited
    Assert "$name`: đóng lúc đang chép" ((Status) -like "QCfile đang làm nốt*" -and $isBusy -and (Dialog) -eq $none) "'$(Status)' sau $($watch.ElapsedMilliseconds) ms, QCfile còn chạy: $isBusy, $(Read-Dialog (Dialog)), cửa sổ: $([Qc]::Describe($qcfile.Id))"
    Click-Close
    Start-Sleep -Milliseconds 700
    Assert "$name`: bấm lần nữa vẫn không mời buộc đóng" ((Dialog) -eq $none) "'$(Status)', $(Read-Dialog (Dialog)), cửa sổ chính còn: $(& $hasMain)"
    $null = Wait-For 10 { $qcfile.HasExited -or [Qc]::Describe($qcfile.Id) }
    Write-Host "Cửa sổ QCfile lúc chép: $([Qc]::Describe($qcfile.Id))"
    # Chép xong thì QCfile hủy cửa sổ trước, có khi hàng chục giây sau mới thoát.
    $null = Wait-For 90 { $qcfile.HasExited -or (-not (& $hasMain) -and -not [Qc]::Describe($qcfile.Id)) }
    if ($qcfile.HasExited) { Write-Host "QCfile thoát ngay khi hết cửa sổ, chưa thử được lúc chờ thoát" }
    else {
        Click-Close
        $null = Wait-For 3 { (Dialog) -ne $none -or $qcfile.HasExited }
        Assert "$name`: hết cửa sổ mà chưa thoát thì không mời buộc đóng" ((Dialog) -eq $none) "'$(Status)', $(Read-Dialog (Dialog)), QCfile còn chạy: $(-not $qcfile.HasExited)"
    }
    $hasExited = $qcfile.WaitForExit(120000)
    Assert "$name`: chép xong thì tự thoát" ($hasExited -and $qcfile.ExitCode -eq $expected) "mã thoát $($qcfile.ExitCode), sau $([math]::Round($watch.Elapsed.TotalSeconds, 1)) giây"
    $copied = @(Get-ChildItem $target -Force)
    Assert "$name`: file chép đủ và đúng" ($copied.Count -eq 1 -and $copied[0].Name -eq "lon.bin" -and (Get-FileHash $copied[0].FullName).Hash -eq $bigHash) "$($copied | ForEach-Object { "$($_.Name) $($_.Length)" })"
    Assert "$name`: phần chạy nền vẫn còn" (-not $watcher.HasExited) "--canh còn: $(-not $watcher.HasExited)"

    # Chỉ còn phần chạy nền.
    Start-Sleep -Milliseconds 1500
    Select-App "qcfile"
    Click-Close
    $text = Read-Dialog (Wait-Dialog 5)
    Assert "$name`: chọn riêng phần chạy nền" ($text -like "*Đây là phần chạy nền của QCfile*") $text
    Answer 2
    Assert "$name`: bấm Hủy thì còn nguyên" (-not $watcher.HasExited) "--canh còn: $(-not $watcher.HasExited)"
    Click-Close
    $null = Wait-Dialog 5
    Answer 100
    Assert "$name`: đồng ý thì mới đóng" ($watcher.WaitForExit(5000)) "'$(Status)'"
    Remove-Item $target -Recurse
}

try {
    # ----- --xem -----
    function Open-Seen($Process, $Shift = 0) { Open $path "--xem $($Process.Id) $($Process.StartTime.ToFileTimeUtc() + $Shift)" }
    # Máy ảo bận thì Notepad mở chậm; chưa có cửa sổ thì app coi nó là chạy nền.
    function Open-Notepad {
        $process = Open "notepad"
        if (-not (Wait-For 20 { [Qc]::Shown($process.Id, "Notepad") -ne $none })) { throw "Notepad không hiện cửa sổ" }
        $process
    }
    $other = Open "charmap"
    $notepad = Open-Notepad
    $app = Open-Seen $notepad
    Find-Controls
    $isChosen = Wait-For 10 $chosen
    Click-Close
    Assert "--xem khi app chưa mở: chọn đúng Notepad" ($isChosen -and $notepad.WaitForExit(6000) -and -not $other.HasExited) "'$(Status)'"

    $notepad = Open-Notepad
    $second = Open-Seen $notepad
    $isHanded = $second.WaitForExit(5000) -and $second.ExitCode -eq 0
    $isChosen = Wait-For 10 $chosen
    Assert "--xem khi app đang mở: có chọn dòng" ($isHanded -and $isChosen) "'$(Status)'"
    $null = (Open-Seen $notepad 1).WaitForExit(5000)
    $null = Wait-For 10 { (Status) -eq "App này đã đóng." }
    $count = [int][Qc]::SendMessage($list, 0x1032, $none, $none) # LVM_GETSELECTEDCOUNT
    Assert "--xem sai giờ tạo: không chọn gì" ((Status) -eq "App này đã đóng." -and $count -eq 0 -and -not (& $enabled)) "'$(Status)', $count dòng được chọn"
    $null = (Open $path "--xem abc 12").WaitForExit(5000)
    Start-Sleep -Milliseconds 500
    Assert "--xem tham số hỏng: chỉ đưa cửa sổ lên" (-not (& $enabled) -and -not $app.HasExited) "'$(Status)'"

    # App chạy nền, lúc đang ở chế độ Ít chi tiết hơn.
    $ping = Start-Process ping -ArgumentList "-n 600 127.0.0.1" -WindowStyle Hidden -PassThru
    $null = $ping.Handle; $null = $opened.Add($ping)
    $null = [Qc]::SendMessage($window, 0x111, [IntPtr]111, $none)
    $isCompact = -not [Qc]::IsWindowVisible($search)
    $null = (Open-Seen $ping).WaitForExit(5000)
    $isChosen = Wait-For 10 $chosen
    Assert "--xem ở chế độ Ít chi tiết hơn: chuyển sang đầy đủ" ($isCompact -and $isChosen -and [Qc]::IsWindowVisible($search)) "chọn được: $isChosen"
    Click-Close
    $text = Read-Dialog (Wait-Dialog 8)
    Assert "App chạy nền khác vẫn được hỏi như cũ" ($text -like "*App chạy nền, không có cửa sổ để đóng nhẹ. File chưa lưu sẽ mất.*") $text
    Answer 100
    Assert "Đóng đúng app đã chọn" ($ping.WaitForExit(5000) -and -not $notepad.HasExited) "'$(Status)'"

    # ----- QCfile thật -----
    $big = Join-Path $source "lon.bin"
    $block = New-Object byte[] (1MB)
    (New-Object Random 7).NextBytes($block)
    $stream = [IO.File]::Create($big)
    foreach ($index in 1..$FileMb) { [BitConverter]::GetBytes($index).CopyTo($block, 0); $stream.Write($block, 0, $block.Length) }
    $stream.Dispose()
    $bigHash = (Get-FileHash $big).Hash
    $small = Join-Path $source "vua.bin"
    $stream = [IO.File]::Create($small)
    foreach ($index in 1..512) { $stream.Write($block, 0, $block.Length) }
    $stream.Dispose()

    $known = Get-Qcfile "v1.7.0"
    $latest = Get-Qcfile ""
    Test-Qcfile $known
    if ($latest.Hash -ne $known.Hash) { Test-Qcfile $latest } else { Write-Host "Bản QCfile mới nhất vẫn là $($known.Version)." }

    $null = $app.CloseMainWindow()
    Assert "Bấm X thì thoát hẳn" ($app.WaitForExit(5000) -and $app.ExitCode -eq 0) "mã thoát $($app.ExitCode)"
} finally {
    $opened | Where-Object { -not $_.HasExited } | ForEach-Object { $_.Kill(); $null = $_.WaitForExit(5000) }
    Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
}
if ($failures.Count) { throw "$($failures.Count) mục lỗi: $($failures -join '; ')" }
