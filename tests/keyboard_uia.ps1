# Run on an interactive Windows desktop after building input_gallery and editor_preview.
param([string]$Examples = "$PSScriptRoot/../target/debug/examples")
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/uia.ps1"
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class SilvanKeyboard {
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
}
'@

function Start-Walkthrough($Demo, $Title, $First) {
    $window = Wait-For $Demo { Find-Window $Demo $Title } $Title
    Wait-For $Demo { Find-Control $window $First } $First | Out-Null
    $handle = [IntPtr]::new($window.Current.NativeWindowHandle)
    $window.SetFocus()
    (New-Object -ComObject WScript.Shell).AppActivate($Demo.Id) | Out-Null
    [SilvanKeyboard]::SetForegroundWindow($handle) | Out-Null
    Wait-For $Demo { [SilvanKeyboard]::GetForegroundWindow() -eq $handle } 'foreground window' | Out-Null
    return $window
}

function Send-Shortcut($Keys) {
    if ($demo.HasExited -or [SilvanKeyboard]::GetForegroundWindow().ToInt64() -ne $window.Current.NativeWindowHandle) {
        throw "Lost the test window before $Keys"
    }
    [Windows.Forms.SendKeys]::SendWait($Keys)
    Start-Sleep -Milliseconds 100
}

function Assert-FocusAfter($Keys, $Name) {
    Send-Shortcut $Keys
    Wait-For $demo {
        $focused = [System.Windows.Automation.AutomationElement]::FocusedElement
        $focused -and $focused.Current.ProcessId -eq $demo.Id -and $focused.Current.Name -eq $Name
    } "focus on $Name after $Keys" | Out-Null
    Write-Host "$Keys -> $Name"
}

Invoke-UiaExample "$Examples/input_gallery.exe" {
    param($demo)
    $window = Start-Walkthrough $demo 'Input gallery' 'Site name'
    Assert-FocusAfter '{TAB}' 'Site name'
    $site = (Find-Control $window 'Site name' ([System.Windows.Automation.ControlType]::Edit)).GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
    $before = $site.Current.Value
    foreach ($keys in 'x','^z','^y','^z','^+z') {
        Send-Shortcut $keys
        $expected = if ($keys -eq '^z') { $before } else { $before + 'x' }
        Wait-For $demo { $site.Current.Value -ceq $expected } "edited value after $keys" | Out-Null
    }
    Assert-FocusAfter '{TAB}' 'Demo password'
    Assert-FocusAfter '+{TAB}' 'Site name'
    Assert-FocusAfter '{TAB}' 'Demo password'
    Assert-FocusAfter '{TAB}' 'Field notes'
    Assert-FocusAfter '{TAB}' 'Habitat'
    $popup = (Find-Control $window 'Habitat' ([System.Windows.Automation.ControlType]::ComboBox)).GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern)
    Send-Shortcut '{ENTER}'
    Wait-For $demo { $popup.Current.ExpandCollapseState -eq 'Expanded' } 'habitat list' | Out-Null
    Send-Shortcut '{DOWN}'
    Assert-FocusAfter '{ESC}' 'Habitat'
    if ($popup.Current.ExpandCollapseState -ne 'Collapsed') { throw 'Habitat remained open' }
    Send-Shortcut '{ENTER}'
    Send-Shortcut '{DOWN}'
    Assert-FocusAfter '{ENTER}' 'Habitat'
    Send-Shortcut '{ENTER}'
    $item = Wait-For $demo { Find-Control $window 'Wetland' ([System.Windows.Automation.ControlType]::ListItem) } 'Wetland'
    if (!$item.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Current.IsSelected) {
        throw 'Wetland was not selected'
    }
    Assert-FocusAfter '{ESC}' 'Habitat'
    Assert-FocusAfter '{TAB}' 'Confidence'
    Assert-FocusAfter '{TAB}' 'First visit'
    Assert-FocusAfter '{RIGHT}' 'Return visit'
    Assert-FocusAfter '{TAB}' 'Flag for follow-up'
    Assert-FocusAfter '{TAB}' 'Preview observation'
    Assert-FocusAfter '{ENTER}' 'Back to notebook'
    Assert-FocusAfter '+{TAB}' 'Back to notebook'
    Assert-FocusAfter '{ESC}' 'Preview observation'
}

Invoke-UiaExample "$Examples/editor_preview.exe" {
    param($demo)
    $window = Start-Walkthrough $demo 'Field notes' 'File'
    Assert-FocusAfter '{TAB}' 'File'
    Assert-FocusAfter '{ENTER}' 'New draft'
    Assert-FocusAfter '{DOWN}' 'Open'
    Assert-FocusAfter '{DOWN}' 'Save'
    Assert-FocusAfter '{DOWN}' 'Save As'
    Assert-FocusAfter '{HOME}' 'New draft'
    Assert-FocusAfter '{ESC}' 'File'
    Assert-FocusAfter '{TAB}' 'Draft'
    Send-Shortcut 'x'
    Assert-FocusAfter '{TAB}' 'Send to preview'
    Assert-FocusAfter '{ENTER}' 'Send to preview'
    Assert-FocusAfter '{TAB}' 'About'
    Assert-FocusAfter '{ENTER}' 'Back to draft'
    Assert-FocusAfter '{ESC}' 'About'
    Assert-FocusAfter '+{TAB}' 'Send to preview'
    Assert-FocusAfter '+{TAB}' 'Draft'
    Assert-FocusAfter '%{F4}' 'Save'
    Assert-FocusAfter '+{TAB}' 'Cancel'
    Assert-FocusAfter '{ENTER}' 'Draft'
    Assert-FocusAfter '%{F4}' 'Save'
    Assert-FocusAfter '{TAB}' 'Discard'
    Send-Shortcut '{ENTER}'
    Wait-For $demo { !(Find-Window $demo 'Field notes') } 'editor close' | Out-Null
    if (!(Find-Window $demo 'Reading copy')) { throw 'Preview did not survive' }
}
