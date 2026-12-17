param([Parameter(Mandatory)][string]$Executable)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/uia.ps1"

# Windows exposes an owned tool window under its owner. Keep the editor
# checks local to the workspace so the inspector cannot satisfy both.
function Find-WorkspaceEditor($Window) {
    $children = $Window.FindAll([System.Windows.Automation.TreeScope]::Children,
        [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($child in $children) {
        if ($child.Current.ControlType -eq [System.Windows.Automation.ControlType]::Window) { continue }
        $editor = Find-Control $child 'Part name A' ([System.Windows.Automation.ControlType]::Edit)
        if ($editor) { return $editor }
    }
}

$testWorkspace = {
    param($app)
    $window = Wait-For $app { Find-Window $app 'Silvan workspace' } 'the workspace'
    $button = [System.Windows.Automation.ControlType]::Button
    $edit = [System.Windows.Automation.ControlType]::Edit
    $tool = [System.Windows.Automation.ControlType]::Window
    $invoke = [System.Windows.Automation.InvokePattern]::Pattern
    $value = [System.Windows.Automation.ValuePattern]::Pattern
    Wait-For $app { Find-Control $window 'Using defaults. workspace layout error (Version)' } 'corrupt layout recovery' | Out-Null
    $field = Wait-For $app { Find-WorkspaceEditor $window } 'the first draft'
    $field.GetCurrentPattern($value).SetValue('Updated plate')
    Wait-For $app { $field.GetCurrentPattern($value).Current.Value -eq 'Updated plate' } 'the updated draft' | Out-Null
    (Find-Control $window 'Float inspector' $button).GetCurrentPattern($invoke).Invoke()
    $child = Wait-For $app { Find-Control $window 'Silvan floating inspector' $tool } 'the destination'
    $draft = Wait-For $app { Find-Control $child 'Part name A' $edit } 'the floating draft'
    Wait-For $app { !(Find-WorkspaceEditor $window) } 'old owner retirement' | Out-Null
    (Find-Control $window 'Save layout' $button).GetCurrentPattern($invoke).Invoke()
    Wait-For $app { (Get-Content -LiteralPath $snapshot -First 1) -like 'SILVAN 1 *' } 'persisted layout' | Out-Null
    if ($draft.GetCurrentPattern($value).Current.Value -ne 'Updated plate') { throw 'Lost the original edit' }
    $draft.GetCurrentPattern($value).SetValue('Returned plate')
    (Find-Control $child 'Dock inspector' $button).GetCurrentPattern($invoke).Invoke()
    $back = Wait-For $app { Find-WorkspaceEditor $window } 'the returned editor'
    Wait-For $app { !(Find-Control $window 'Silvan floating inspector' $tool) } 'destination retirement' | Out-Null
    if ($back.GetCurrentPattern($value).Current.Value -ne 'Returned plate') { throw 'Lost the floating edit' }
    (Find-Control $window 'Hide layers' $button).GetCurrentPattern($invoke).Invoke()
    Wait-For $app { !(Find-Control $window 'Layers') } 'closed panel' | Out-Null
    (Find-Control $window 'Reopen' $button).GetCurrentPattern($invoke).Invoke()
    Wait-For $app { Find-Control $window 'Layers' } 'reopened panel' | Out-Null
    (Find-Control $window 'Restore layout' $button).GetCurrentPattern($invoke).Invoke()
    $restored = Wait-For $app { Find-Control $window 'Silvan floating inspector' $tool } 'restored window'
    $restoredField = Wait-For $app { Find-Control $restored 'Part name A' $edit } 'restored editor'
    if ($restoredField.GetCurrentPattern($value).Current.Value -ne 'Returned plate') { throw 'Restore overwrote newer draft' }
    $restored.GetCurrentPattern([System.Windows.Automation.WindowPattern]::Pattern).Close()
    Wait-For $app { Find-WorkspaceEditor $window } 'redock on native close' | Out-Null
    $app.Refresh()
    if (!$app.CloseMainWindow()) { throw 'Cannot request workspace close' }
    $save = Wait-For $app { Find-Control $window 'Save and close' $button } 'the dirty document dialog'
    $save.GetCurrentPattern($invoke).Invoke()
    if (!$app.WaitForExit(10000) -or $app.ExitCode) { throw 'Save and close failed' }
    Write-Host 'Verified corrupt input, native edits, float and return, single owner, hide and reopen, saved layout, dirty prompt and save.'
}

$snapshot = [System.IO.Path]::GetTempFileName()
try {
    Set-Content -LiteralPath $snapshot -Value 'SILVAN 999' -Encoding ASCII
    Invoke-UiaExample $Executable $testWorkspace ('--layout "' + $snapshot + '"')
} finally {
    Remove-Item -LiteralPath $snapshot
}
