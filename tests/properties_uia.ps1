param([Parameter(Mandatory)][string]$Executable)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/uia.ps1"

Invoke-UiaExample $Executable {
    param($app)
    $window = Wait-For $app { Find-Window $app 'Silvan CAD workbench' } 'the workbench'
    $button = [System.Windows.Automation.ControlType]::Button
    $edit = [System.Windows.Automation.ControlType]::Edit
    $invoke = [System.Windows.Automation.InvokePattern]::Pattern
    $value = [System.Windows.Automation.ValuePattern]::Pattern
    $range = [System.Windows.Automation.RangeValuePattern]::Pattern
    $width = Wait-For $app { Find-Control $window 'Width (mm)' $edit } 'the width editor'
    $width.SetFocus()
    $width.GetCurrentPattern($value).SetValue('1 mm + 2 deg')
    Wait-For $app { Find-Control $window 'Incompatible dimensions.' } 'the validation error' | Out-Null
    $width.GetCurrentPattern($value).SetValue('1/2 in + 2 mm')
    Wait-For $app { $width.GetCurrentPattern($value).Current.Value -eq '14.700' } 'the converted length' | Out-Null
    (Find-Control $window 'Undo' $button).GetCurrentPattern($invoke).Invoke()
    Wait-For $app { $width.GetCurrentPattern($value).Current.Value -eq '' } 'the original mixed state' | Out-Null
    (Find-Control $window 'Redo' $button).GetCurrentPattern($invoke).Invoke()
    Wait-For $app { $width.GetCurrentPattern($value).Current.Value -eq '14.700' } 'the reapplied width' | Out-Null
    $slider = Find-Control $window 'Label column width in percent'
    $slider.GetCurrentPattern($range).SetValue(48)
    Wait-For $app { $slider.GetCurrentPattern($range).Current.Value -eq 48 } 'resizing without dragging' | Out-Null
    $toggle = Find-Control $window 'Toggle visibility' $button
    $toggle.GetCurrentPattern($invoke).Invoke()
    Wait-For $app { Find-Control $window 'Plate 1002 hidden' } 'the hidden part' | Out-Null
    $toggle.GetCurrentPattern($invoke).Invoke()
    Wait-For $app { !(Find-Control $window 'Plate 1002 hidden') } 'the visible part' | Out-Null
    (Find-Control $window 'Reset Width' $button).GetCurrentPattern($invoke).Invoke()
    Wait-For $app { $width.GetCurrentPattern($value).Current.Value -eq '10.000' } 'the default width' | Out-Null
    Write-Host 'Verified dimension feedback, mixed selection, history, resize, visibility and reset through UI Automation.'
}
