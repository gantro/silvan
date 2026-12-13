param([Parameter(Mandatory)][string]$Executable)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/uia.ps1"

Invoke-UiaExample $Executable {
    param($app)
    $window = Wait-For $app { Find-Window $app 'First window' } 'the window'
    Wait-For $app { Find-Control $window 'Count 0' } 'initial count' | Out-Null
    $button = Find-Control $window 'Add one' ([System.Windows.Automation.ControlType]::Button)
    $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-For $app { Find-Control $window 'Count 1' } 'updated count' | Out-Null
    Write-Host 'First window opened and Add one changed Count 0 to Count 1.'
}
