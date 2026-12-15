param([Parameter(Mandatory)][string]$Executable)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/uia.ps1"

Invoke-UiaExample $Executable {
    param($app)
    $window = Wait-For $app { Find-Window $app 'Part inspector' } 'the inspector'
    $tree = Wait-For $app { Find-Control $window 'Parts' ([System.Windows.Automation.ControlType]::Tree) } 'the parts tree'
    $item = [System.Windows.Automation.ControlType]::TreeItem
    $assembly = Find-Control $tree 'Assembly' $item
    $base = Find-Control $tree 'Base' $item
    $cap = Find-Control $tree 'Cap' $item
    $selection = [System.Windows.Automation.SelectionItemPattern]::Pattern
    if (!$cap.GetCurrentPattern($selection).Current.IsSelected) { throw 'Cap did not start selected' }
    $base.SetFocus()
    $base.GetCurrentPattern($selection).Select()
    Wait-For $app { Find-Control $window 'Base width (mm)' ([System.Windows.Automation.ControlType]::Spinner) } 'the selected width' | Out-Null
    if (!$base.GetCurrentPattern($selection).Current.IsSelected) { throw 'Base selection missing' }
    $branch = $assembly.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern)
    $branch.Collapse()
    Wait-For $app { !(Find-Control $tree 'Base' $item) } 'child removal' | Out-Null
    Wait-For $app { $assembly.Current.HasKeyboardFocus } 'focus on Assembly' | Out-Null
    $branch.Expand()
    $restored = Wait-For $app { Find-Control $tree 'Base' $item } 'reopened branch'
    if (!$restored.GetCurrentPattern($selection).Current.IsSelected) { throw 'Selection lost on collapse' }
    $width = Find-Control $window 'Base width (mm)' ([System.Windows.Automation.ControlType]::Spinner)
    $width.GetCurrentPattern([System.Windows.Automation.RangeValuePattern]::Pattern).SetValue(115)
    Wait-For $app { Find-Control $window 'Parts drawing. Base at 100, 65. 115 by 90 mm' } 'updated drawing description' | Out-Null
    Write-Host 'Tree selection, collapse focus, re-expansion, numeric edit and drawing description passed.'
}
