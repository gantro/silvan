# Requires two physical Windows displays with different scale settings.
param([string]$Executable = "$PSScriptRoot/../target/debug/examples/editor_preview.exe")
$ErrorActionPreference = 'Stop'
Add-Type @'
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Runtime.InteropServices;
public static class SilvanDpi {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int left, top, right, bottom; }
    private delegate bool MonitorCallback(IntPtr monitor, IntPtr dc, ref Rect rect, IntPtr state);
    [DllImport("user32")] private static extern bool EnumDisplayMonitors(IntPtr dc, IntPtr clip, MonitorCallback callback, IntPtr state);
    [DllImport("user32")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32", SetLastError=true)] private static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int width, int height, uint flags);
    [DllImport("user32")] public static extern uint GetDpiForWindow(IntPtr hwnd);
    public static Rect[] Monitors() {
        var rects = new List<Rect>();
        MonitorCallback collect = delegate(IntPtr monitor, IntPtr dc, ref Rect rect, IntPtr state) { rects.Add(rect); return true; };
        if (!EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, collect, IntPtr.Zero)) throw new Win32Exception();
        return rects.ToArray();
    }
    public static void Move(IntPtr window, Rect monitor) {
        if (!SetWindowPos(window, IntPtr.Zero, monitor.left + 32, monitor.top + 32, 0, 0, 0x15)) throw new Win32Exception();
    }
}
'@

# Win32 monitor positions and UI Automation bounds must use the same physical coordinate system.
$originalContext = [SilvanDpi]::SetThreadDpiAwarenessContext([IntPtr]::new(-4))
try {
    . "$PSScriptRoot/uia.ps1"
    $monitors = [SilvanDpi]::Monitors()
    if ($monitors.Length -lt 2) { throw 'Mixed-DPI verification needs two monitors.' }
    Invoke-UiaExample $Executable {
        param($app)
        $editor = Wait-For $app { Find-Window $app 'Field notes' } 'editor'
        $preview = Wait-For $app { Find-Window $app 'Reading copy' } 'preview'
        $hwnd = [IntPtr]::new($editor.Current.NativeWindowHandle)
        $peer = [IntPtr]::new($preview.Current.NativeWindowHandle)
        [SilvanDpi]::Move($peer, $monitors[0])
        $peerDpi = [SilvanDpi]::GetDpiForWindow($peer)
        $field = Wait-For $app { Find-Control $editor 'Draft' ([System.Windows.Automation.ControlType]::Edit) } 'draft'
        $value = $field.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
        $value.SetValue('Mixed DPI field note')
        Wait-For $app { $value.Current.Value -ceq 'Mixed DPI field note' } 'committed draft' | Out-Null
        $field.SetFocus()
        Wait-For $app { $field.Current.HasKeyboardFocus } 'draft focus' | Out-Null
        $text = $field.GetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern)
        $text.DocumentRange.Select()
        Wait-For $app { ($text.GetSelection())[0].GetText(-1) -eq 'Mixed DPI field note' } 'draft selection' | Out-Null
        $observed = @()
        foreach ($monitor in @($monitors[0], $monitors[1], $monitors[0])) {
            [SilvanDpi]::Move($hwnd, $monitor)
            $dpi = [SilvanDpi]::GetDpiForWindow($hwnd)
            $height = Wait-For $app {
                $bounds = $field.Current.BoundingRectangle
                if ($bounds.X -ge $monitor.left -and $bounds.X -lt $monitor.right -and
                    [Math]::Abs($bounds.Height - 110 * $dpi / 96) -le 2) { $bounds.Height }
            } "110 CSS pixel draft at $dpi DPI"
            if ($value.Current.Value -cne 'Mixed DPI field note') { throw 'Lost draft during scale change' }
            if (!$field.Current.HasKeyboardFocus -or ($text.GetSelection())[0].GetText(-1) -cne 'Mixed DPI field note') { throw 'Lost focus or selection during scale change' }
            if ([SilvanDpi]::GetDpiForWindow($peer) -ne $peerDpi) { throw 'Preview moved with editor' }
            $observed += $dpi
            Write-Output "Editor DPI $dpi, Draft UIA height $height physical pixels, preview DPI $peerDpi"
        }
        if ($observed[0] -eq $observed[1] -or $observed[0] -ne $observed[2]) { throw 'Expected a round trip between different monitor scales.' }
    }
} finally {
    $null = [SilvanDpi]::SetThreadDpiAwarenessContext($originalContext)
}
