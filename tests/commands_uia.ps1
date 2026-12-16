param([Parameter(Mandatory)][string]$Executable)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/uia.ps1"

Invoke-UiaExample $Executable {
    param($app)
    $window = Wait-For $app { Find-Window $app 'Silvan command studio' } 'the command studio'
    $button = [System.Windows.Automation.ControlType]::Button
    $item = [System.Windows.Automation.ControlType]::MenuItem
    $expand = [System.Windows.Automation.ExpandCollapsePattern]::Pattern
    $invoke = [System.Windows.Automation.InvokePattern]::Pattern
    $view = Wait-For $app { Find-Control $window 'View' $button } 'the menu opener'
    $view.SetFocus()
    $view.GetCurrentPattern($expand).Expand()
    $display = Wait-For $app { Find-Control $window 'Display' $item } 'the submenu opener'
    $display.GetCurrentPattern($expand).Expand()
    $checkBox = [System.Windows.Automation.ControlType]::CheckBox
    $grid = Wait-For $app { Find-Control $window 'Show grid' $checkBox } 'the grid command'
    Wait-For $app { $grid.Current.HasKeyboardFocus } 'first enabled command focus' | Out-Null
    $lock = Wait-For $app { Find-Control $window 'Lock selection' $item } 'the disabled command'
    if ($lock.Current.IsEnabled) { throw 'Lock should be disabled' }
    $grid.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
    Wait-For $app { $view.Current.HasKeyboardFocus } 'focus restoration' | Out-Null
    $toggle = (Find-Control $window 'Show grid' $button).GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
    if ($toggle.Current.ToggleState -ne [System.Windows.Automation.ToggleState]::On) { throw 'Toolbar state did not follow the menu' }
    $find = Find-Control $window 'Find command' $button
    $find.GetCurrentPattern($expand).Expand()
    $query = Wait-For $app { Find-Control $window 'Find command' ([System.Windows.Automation.ControlType]::Edit) } 'the palette search field'
    $query.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue('Fit part')
    Wait-For $app { !(Find-Control $window 'Show grid' $checkBox) } 'removal of unmatched commands' | Out-Null
    $fit = Wait-For $app { Find-Control $window 'Fit part' $item } 'filtered result'
    $fit.GetCurrentPattern($invoke).Invoke()
    Wait-For $app { $find.Current.HasKeyboardFocus } 'palette focus restoration' | Out-Null
    $more = Wait-For $app { Find-Control $window 'More' $button } 'the toolbar overflow'
    foreach ($name in 'Bind grid to F6', 'Restore defaults') {
        $more.GetCurrentPattern($expand).Expand()
        $action = Wait-For $app { Find-Control $window $name $item } $name
        $action.GetCurrentPattern($invoke).Invoke()
        Wait-For $app { $more.Current.HasKeyboardFocus -and !(Find-Control $window $name $item) } 'overflow focus restoration' | Out-Null
    }
    Write-Host 'Verified submenu, focus, toggle, toolbar overflow, restore, filtering and palette invocation.'
}
