# Native AccessKit smoke test for the three-column field note index.
param([string]$Executable = "$PSScriptRoot/../target/debug/examples/note_index.exe")
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/uia.ps1"

Invoke-UiaExample $Executable {
    param($app)
    $window = Wait-For $app { Find-Window $app 'Field note index' } 'the note index window'
    $meter = Wait-For $app { Find-Control $window 'Note 1: review 0/4' } 'the first review cell'
    $invoke = [System.Windows.Automation.InvokePattern]::Pattern
    $meter.GetCurrentPattern($invoke).Invoke()
    Wait-For $app { Find-Control $window 'Note 1: review 1/4' } 'the edited review cell' | Out-Null
    $header = Find-Control $window 'Note'
    $header.GetCurrentPattern($invoke).Invoke()
    $header.GetCurrentPattern($invoke).Invoke()
    Wait-For $app { Find-Control $window 'Note 100000: review 0/4' } 'descending record order' | Out-Null
    $header.GetCurrentPattern($invoke).Invoke()
    Wait-For $app { Find-Control $window 'Note 1: review 1/4' } 'the remounted review cell' | Out-Null
    Write-Output 'Windows UI Automation activated a review cell, sorted the table and recovered the edit.'
}
