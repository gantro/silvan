param([Parameter(Mandatory)][string]$Executable)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/uia.ps1"

Invoke-UiaExample $Executable {
    param($app)
    $window = Wait-For $app { Find-Window $app 'Silvan assembly explorer' } 'the assembly explorer'
    $tree = Wait-For $app { Find-Control $window 'Assembly' ([System.Windows.Automation.ControlType]::Tree) } 'the assembly tree'
    $item = [System.Windows.Automation.ControlType]::TreeItem
    $select = [System.Windows.Automation.SelectionItemPattern]::Pattern
    $expand = [System.Windows.Automation.ExpandCollapsePattern]::Pattern
    $part = Wait-For $app { Find-Control $tree 'Part 0-2' $item } 'the mounted part'
    $part.SetFocus()
    $part.GetCurrentPattern($select).Select()
    Wait-For $app { $part.Current.HasKeyboardFocus -and $part.GetCurrentPattern($select).Current.IsSelected } 'part selection' | Out-Null
    $group = Find-Control $tree 'Group 0' $item
    $group.GetCurrentPattern($expand).Collapse()
    Wait-For $app { $group.Current.HasKeyboardFocus -and !(Find-Control $tree 'Part 0-2' $item) } 'collapse and focus repair' | Out-Null
    $group.GetCurrentPattern($expand).Expand()
    $again = Wait-For $app { Find-Control $tree 'Part 0-2' $item } 'the remounted part'
    if (!$again.GetCurrentPattern($select).Current.IsSelected) { throw 'Lost selection' }
    $library = Find-Control $tree 'Supplier library' $item
    $library.GetCurrentPattern($expand).Expand()
    Wait-For $app { Find-Control $tree 'Imported coupling' $item } 'the delayed result' | Out-Null
    $filter = Find-Control $window 'Filter parts' ([System.Windows.Automation.ControlType]::Edit)
    $filter.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue('Part 999-99')
    Wait-For $app { Find-Control $tree 'Part 999-99' $item } 'the final filtered part' | Out-Null
    if (Find-Control $tree 'Part 0-2' $item) { throw 'Filtering retained an unrelated part' }
    Write-Host 'Verified selection, focus repair, delayed loading and filtering in the virtual tree.'
}
