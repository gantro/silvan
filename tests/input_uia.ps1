# Run after cargo build --locked -p silvan --example input_gallery on Windows.
param([string]$Executable = "$PSScriptRoot/../target/debug/examples/input_gallery.exe")
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/uia.ps1"

Invoke-UiaExample $Executable {
    param($gallery)
    $field = Wait-For $gallery {
        Find-Control (Find-Window $gallery 'Input gallery') 'Site name' ([System.Windows.Automation.ControlType]::Edit)
    } 'the accessible site name field'
    $window = Find-Window $gallery 'Input gallery'
    $value = $field.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
    $value.SetValue('Glacier station')
    Wait-For $gallery { $value.Current.Value -eq 'Glacier station' } 'the edited value' | Out-Null
    $flag = Find-Control $window 'Flag for follow-up' ([System.Windows.Automation.ControlType]::CheckBox)
    $toggle = $flag.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
    $toggle.Toggle()
    Wait-For $gallery { $toggle.Current.ToggleState -eq 'On' } 'the checked state' | Out-Null
    $open = Find-Control $window 'Preview observation'
    $open.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    $close = Wait-For $gallery { Find-Control $window 'Back to notebook' } 'the modal dialog'
    if (Find-Control $window 'Site name') { throw 'Background controls remained accessible while modal' }
    $close.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-For $gallery { Find-Control $window 'Site name' } 'return to the form' | Out-Null
    Write-Output 'Windows UI Automation verified text editing, toggle, modal scope and dismissal.'
}
