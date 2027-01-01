# Thử màu của giao diện: nền sáng, nền tối, tương phản cao, đổi lúc app đang mở, và phím mở thực đơn.
# Chỉ dùng trên máy ảo GitHub: script này đổi cài đặt màu của Windows.
param([string]$Exe = "target\x86_64-pc-windows-msvc\release\qctaskmanager.exe", [string]$Out = "shots")
$ErrorActionPreference = "Stop"
if (-not $env:GITHUB_ACTIONS) { throw "Chỉ chạy trên GitHub Actions" }
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Look {
    public struct Rect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] public struct Contrast { public int Size; public uint Flags; public IntPtr Scheme; }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, IntPtr b);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, string b);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr w, int id);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr w, out Rect r);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr w, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr w);
    [DllImport("user32.dll")] public static extern uint GetGuiResources(IntPtr process, uint kind);
    [DllImport("user32.dll")] public static extern uint GetSysColor(int index);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string name, string title);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool SystemParametersInfoW(uint action, uint size, ref Contrast value, uint flags);
    public static bool SetContrast(bool on) {
        var value = new Contrast { Size = Marshal.SizeOf(typeof(Contrast)) };
        SystemParametersInfoW(0x42, (uint)value.Size, ref value, 0); // SPI_GETHIGHCONTRAST
        value.Flags = on ? value.Flags | 1 : value.Flags & ~1u;
        return SystemParametersInfoW(0x43, (uint)value.Size, ref value, 3); // SPI_SETHIGHCONTRAST, ghi lại và báo cho mọi app
    }
}
"@
$failures = New-Object Collections.ArrayList
function Assert($Name, $Pass, $Detail) {
    Write-Host "$(if ($Pass) { 'ĐẠT' } else { 'LỖI' })  $Name`: $Detail"
    if (-not $Pass) { $null = $failures.Add($Name) }
}
$none = [IntPtr]::Zero
$personalize = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
$contrast = "HKCU:\Control Panel\Accessibility\HighContrast"
if (-not (Test-Path $personalize)) { $null = New-Item $personalize -Force }
$before = (Get-Item $personalize).GetValue("AppsUseLightTheme")
function Set-Light($Value) {
    Set-ItemProperty $personalize -Name AppsUseLightTheme -Value $Value -Type DWord
    $null = [Look]::SendMessage($window, 0x1A, $none, "ImmersiveColorSet") # WM_SETTINGCHANGE
}
New-Item $Out -ItemType Directory -Force | Out-Null
# Chụp vùng trong của cửa sổ rồi xem màu ở từng điểm. Số âm là tính từ mép phải, mép dưới.
function Read-Colors($File, $Points) {
    Start-Sleep -Milliseconds 700
    $r = New-Object Look+Rect
    $null = [Look]::GetClientRect($window, [ref]$r)
    $image = New-Object Drawing.Bitmap $r.Right, $r.Bottom
    $canvas = [Drawing.Graphics]::FromImage($image)
    $dc = $canvas.GetHdc(); $null = [Look]::PrintWindow($window, $dc, 3); $canvas.ReleaseHdc($dc)
    $image.Save((Join-Path (Resolve-Path $Out).Path $File))
    $found = foreach ($point in $Points) {
        $x, $y = $point
        if ($x -lt 0) { $x += $r.Right }
        if ($y -lt 0) { $y += $r.Bottom }
        $color = $image.GetPixel($x, $y)
        "{0:X2}{1:X2}{2:X2}" -f $color.R, $color.G, $color.B
    }
    $image.Dispose()
    $found -join " "
}
# Độ sáng từ 0 đến 255 ở giữa rãnh thanh cuộn và ở thực đơn đang mở.
function Get-Light($Hex) { ([Convert]::ToInt32($Hex.Substring(0, 2), 16) + [Convert]::ToInt32($Hex.Substring(2, 2), 16) + [Convert]::ToInt32($Hex.Substring(4, 2), 16)) / 3 }
function Read-Menu($File) {
    $null = [Look]::SetForegroundWindow($window)
    [Windows.Forms.SendKeys]::SendWait("%c"); Start-Sleep -Milliseconds 500
    $main, $script:window = $window, [Look]::FindWindow("#32768", $null)
    $found = Read-Colors $File @(@(6, 6), @(-6, -6))
    $script:window = $main
    [Windows.Forms.SendKeys]::SendWait("{ESC}"); Start-Sleep -Milliseconds 300
    $found
}
# Nền, khung, viền khung, mục đang mở ở cột trái, nút Ít chi tiết hơn, nút Đóng app.
$points = @(@(4, 300), @(-200, -60), @(134, 300), @(124, 55), @(20, -22), @(-20, -32))
$app = $null
try {
    Set-ItemProperty $personalize -Name AppsUseLightTheme -Value 1 -Type DWord
    $app = Start-Process (Resolve-Path $Exe).Path -PassThru
    $null = $app.Handle
    Start-Sleep -Seconds 4
    $app.Refresh(); $window = $app.MainWindowHandle
    $dpi = [Look]::GetDpiForWindow($window)
    if ($dpi -ne 96) { throw "Máy ảo có DPI $dpi, các điểm đo chỉ đúng ở 96" }
    $light = Read-Colors "sang.png" $points
    Assert "Nền sáng đúng màu" ($light -eq "F1F3F6 FFFFFF E1E5EA DCE9F8 FFFFFF E1E5EA") $light
    # Cao của dòng và đầu cột.
    $list = [Look]::GetDlgItem($window, 101)
    $r = New-Object Look+Rect
    $null = [Look]::GetClientRect([Look]::SendMessage($list, 0x101F, $none, $none), [ref]$r) # LVM_GETHEADER
    Assert "Đầu cột cao 45" ($r.Bottom -eq 45) "$($r.Bottom)"
    $page = [int][Look]::SendMessage($list, 0x1028, $none, $none) # LVM_GETCOUNTPERPAGE
    $null = [Look]::GetClientRect($list, [ref]$r)
    Assert "Dòng cao 26" ($page -eq [math]::Floor(($r.Bottom - 45) / 26)) "$page dòng trong $($r.Bottom - 45) điểm"

    Set-Light 0
    $dark = Read-Colors "toi.png" $points
    Assert "Đổi sang nền tối lúc đang mở" ($dark -eq "1E2125 282C31 383D44 2B4562 282C31 383D44") $dark
    $bar = @(-20, -70) # Cuối rãnh thanh cuộn của danh sách.
    $found = Read-Colors "toi-cuon.png" @(, $bar)
    Assert "Thanh cuộn tối" ((Get-Light $found) -lt 110) $found
    $found = Read-Menu "toi-thuc-don.png"
    Assert "Thực đơn tối" ((Get-Light $found) -lt 110) $found
    $nav = [Look]::GetDlgItem($window, 104)
    foreach ($tab in 1..7) {
        $null = [Look]::SendMessage($nav, 0x186, [IntPtr]$tab, $none)
        $null = [Look]::SendMessage($window, 0x111, [IntPtr]0x10068, $nav)
        Start-Sleep -Seconds 1
        $found = Read-Colors "toi-$tab.png" @(@(4, 300), @(137, 300), @(134, 300))
        Assert "Tab $tab nền tối" ($found -eq "1E2125 282C31 383D44") $found
    }
    foreach ($round in 1..5) { Set-Light ($round % 2); Start-Sleep -Milliseconds 50 }
    Start-Sleep -Seconds 1
    $gdi, $user = [Look]::GetGuiResources($app.Handle, 0), [Look]::GetGuiResources($app.Handle, 1)
    foreach ($round in 1..50) { Set-Light ($round % 2); Start-Sleep -Milliseconds 50 }
    Start-Sleep -Seconds 1
    $gdiNow, $userNow = [Look]::GetGuiResources($app.Handle, 0), [Look]::GetGuiResources($app.Handle, 1)
    Assert "Đổi màu 50 lần không sót phông hay ảnh" ($gdiNow -le $gdi + 3 -and $userNow -le $user + 3) "GDI $gdi thành $gdiNow, USER $user thành $userNow"

    Set-Light 1
    $null = [Look]::SendMessage($nav, 0x186, $none, $none)
    $null = [Look]::SendMessage($window, 0x111, [IntPtr]0x10068, $nav)
    $null = [Look]::SetForegroundWindow($window)
    $found = Read-Colors "sang-cuon.png" @(, $bar)
    Assert "Đổi về nền sáng thì thanh cuộn sáng lại" ((Get-Light $found) -gt 180) $found
    $found = Read-Menu "sang-thuc-don.png"
    Assert "Đổi về nền sáng thì thực đơn sáng lại" ((Get-Light $found) -gt 180) $found
    foreach ($keys in "%t", "%c", "%x") {
        [Windows.Forms.SendKeys]::SendWait($keys); Start-Sleep -Milliseconds 500
        $isOpen = [Look]::IsWindowVisible([Look]::FindWindow("#32768", $null))
        [Windows.Forms.SendKeys]::SendWait("{ESC}"); Start-Sleep -Milliseconds 300
        Assert "Phím $keys mở thực đơn" $isOpen "$isOpen"
    }
    [Windows.Forms.SendKeys]::SendWait("{F10} "); Start-Sleep -Milliseconds 500
    $isOpen = [Look]::IsWindowVisible([Look]::FindWindow("#32768", $null))
    [Windows.Forms.SendKeys]::SendWait("{ESC}")
    Assert "F10 rồi phím cách mở thực đơn Tệp" $isOpen "$isOpen"

    $flags = (Get-Item $contrast).GetValue("Flags")
    $null = [Look]::SetContrast($true); Start-Sleep -Seconds 5
    $flagsOn = (Get-Item $contrast).GetValue("Flags")
    $window32 = [Look]::GetSysColor(5) # COLOR_WINDOW
    $wanted = "{0:X2}{1:X2}{2:X2}" -f ($window32 -band 0xFF), ($window32 -shr 8 -band 0xFF), ($window32 -shr 16 -band 0xFF)
    $found = Read-Colors "tuong-phan-cao.png" @(@(4, 300), @(-200, -60))
    $null = [Look]::SetContrast($false); Start-Sleep -Seconds 5
    Assert "Windows ghi cờ tương phản cao vào registry" (([int]$flags -band 1) -eq 0 -and ([int]$flagsOn -band 1) -eq 1) "$flags thành $flagsOn"
    Assert "Tương phản cao dùng màu của Windows" ($found -eq "$wanted $wanted") "$found, Windows $wanted"
    $found = Read-Colors "sang-lai.png" $points
    Assert "Tắt tương phản cao thì trở lại nền sáng" ($found -eq $light) $found

    # Mở app khi Windows đã ở nền tối sẵn.
    $null = $app.CloseMainWindow(); $null = $app.WaitForExit(5000)
    Set-ItemProperty $personalize -Name AppsUseLightTheme -Value 0 -Type DWord
    $app = Start-Process (Resolve-Path $Exe).Path -PassThru
    $null = $app.Handle
    Start-Sleep -Seconds 4
    $app.Refresh(); $window = $app.MainWindowHandle
    $found = Read-Colors "toi-tu-dau.png" ($points + , $bar)
    $own, $scroll = $found.Substring(0, 41), $found.Substring(42)
    Assert "Mở lên đã tối" ($own -eq $dark -and (Get-Light $scroll) -lt 110) $found
    $found = Read-Menu "toi-tu-dau-thuc-don.png"
    Assert "Mở lên đã tối: thực đơn tối" ((Get-Light $found) -lt 110) $found
} finally {
    if ($app -and -not $app.HasExited) { $null = $app.CloseMainWindow(); if (-not $app.WaitForExit(5000)) { $app.Kill() } }
    if ($null -eq $before) { Remove-ItemProperty $personalize -Name AppsUseLightTheme } else { Set-ItemProperty $personalize -Name AppsUseLightTheme -Value $before }
}
if ($failures.Count) { throw "$($failures.Count) mục lỗi: $($failures -join '; ')" }
exit 0
