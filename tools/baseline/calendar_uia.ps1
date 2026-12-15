param([Parameter(Mandatory)][string]$Executable)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/../../tests/uia.ps1"

Invoke-UiaExample $Executable {
    param($app)
    $window = Wait-For $app { Find-Window $app 'Calendar evaluation' } 'the calendar'
    $button = [System.Windows.Automation.ControlType]::Button
    $choose = Wait-For $app { Find-Control $window 'Choose date' $button } 'the opener'
    $invoke = [System.Windows.Automation.InvokePattern]::Pattern
    $choose.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
    $day = Wait-For $app { Find-Control $window 'February 29, 2024' $button } 'the leap day'
    $early = Find-Control $window 'February 4, 2024' $button
    if (!$early -or $early.Current.IsEnabled) { throw 'Lower bound missing' }
    $patterns = $day.GetSupportedPatterns() | ForEach-Object { $_.ProgrammaticName }
    $grid = Find-Control $window 'February dates' ([System.Windows.Automation.ControlType]::DataGrid)
    Write-Host "Leap day $($day.Current.ControlType.ProgrammaticName) patterns=$patterns grid=$([bool]$grid)"
    $day.GetCurrentPattern($invoke).Invoke()
    Wait-For $app { Find-Control $window 'Committed 2024-02-29' } 'the saved date' | Out-Null
    Wait-For $app { $choose.Current.HasKeyboardFocus } 'focus return' | Out-Null
    Write-Host 'Disabled day, leap day, commit and focus return verified.'
}
