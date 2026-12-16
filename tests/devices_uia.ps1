param([Parameter(Mandatory)][string]$Executable, [switch]$Monitors)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/uia.ps1"

Invoke-UiaExample $Executable {
    param($app)
    $window = Wait-For $app { Find-Window $app 'Silvan CAD workbench' } 'the workbench'
    $button = [System.Windows.Automation.ControlType]::Button
    $invoke = [System.Windows.Automation.InvokePattern]::Pattern
    foreach ($name in 'Pan right','Zoom in','Orbit','Fit view','Contrast','Inspect input') {
        $control = Wait-For $app { Find-Control $window $name $button } $name
        $control.SetFocus()
        $control.GetCurrentPattern($invoke).Invoke()
    }
    Wait-For $app {
        $window.FindAll([System.Windows.Automation.TreeScope]::Descendants,
            [System.Windows.Automation.Condition]::TrueCondition) |
            Where-Object { $_.Current.Name -like 'Observed*controller absent*' }
    } 'the input capability report' | Out-Null
    $dot = [char]183
    $summary = "3 selected $dot mixed widths $dot 0 hidden"
    Wait-For $app { Find-Control $window $summary } 'mixed selection summary' | Out-Null
    (Find-Control $window 'Toggle visibility' $button).GetCurrentPattern($invoke).Invoke()
    Wait-For $app { Find-Control $window "3 selected $dot mixed widths $dot 3 hidden" } 'updated selection summary' | Out-Null
    Write-Host 'Verified viewport actions, contrast, missing controller and live model summary via UI Automation.'
}
if (!$Monitors) { return }

Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class SilvanMonitorProbe {
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr window);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int w, int h, uint flags);
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
}
'@
$previous = [SilvanMonitorProbe]::SetThreadDpiAwarenessContext([IntPtr](-4))
try {
    Invoke-UiaExample $Executable {
        param($app)
        $window = Wait-For $app { Find-Window $app 'Silvan CAD workbench' } 'monitor probe'
        Wait-For $app { Find-Control $window 'Monitor probe armed' } 'a captured test stroke' | Out-Null
        $hwnd = [IntPtr]$window.Current.NativeWindowHandle
        $originDisplay = [System.Windows.Forms.Screen]::FromHandle($hwnd)
        $away = [System.Windows.Forms.Screen]::AllScreens |
            Where-Object { $_.DeviceName -ne $originDisplay.DeviceName } | Select-Object -First 1
        if (!$away) { throw 'Two displays with different scaling are required.' }
        $start = [SilvanMonitorProbe]::GetDpiForWindow($hwnd)
        $dpis = @($start)
        foreach ($screen in $away, $originDisplay) {
            $area = $screen.WorkingArea
            if (![SilvanMonitorProbe]::SetWindowPos($hwnd, [IntPtr]::Zero, $area.X+10, $area.Y+10, 0, 0, 0x15)) {
                throw 'Could not move the test window.'
            }
            $state = if ($screen -eq $away) { 'Monitor probe composing' } else { 'Monitor probe passed' }
            Wait-For $app { Find-Control $window $state } $state | Out-Null
            $dpis += [SilvanMonitorProbe]::GetDpiForWindow($hwnd)
        }
        if ($dpis[1] -eq $start -or $dpis[2] -ne $start) { throw "Unexpected DPI sequence $dpis" }
        Write-Host "Verified capture cancellation, focus and synthetic composition across DPI $dpis."
    } '--monitor-smoke'
} finally {
    $null = [SilvanMonitorProbe]::SetThreadDpiAwarenessContext($previous)
}
