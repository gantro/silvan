# Real Windows common dialogs and the AccessKit UI Automation bridge.
param([string]$Executable = "$PSScriptRoot/../target/debug/examples/editor_preview.exe")
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/uia.ps1"
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class SilvanDialogWindow {
    [DllImport("user32", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32")] static extern IntPtr GetWindow(IntPtr window, uint command);
    [DllImport("user32")] public static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32")] static extern bool PostMessageW(IntPtr window, uint message, IntPtr w, IntPtr l);
    [DllImport("user32")] public static extern IntPtr GetDlgItem(IntPtr dialog, int id);
    [DllImport("user32")] public static extern bool IsWindowEnabled(IntPtr window);
    [DllImport("user32")] public static extern IntPtr GetLastActivePopup(IntPtr window);
    [DllImport("user32")] static extern IntPtr SendMessageW(IntPtr window, uint message, IntPtr w, IntPtr l);
    public static void TypeName(IntPtr edit, string value) {
        SendMessageW(edit, 0x00b1, IntPtr.Zero, new IntPtr(-1)); // EM_SETSEL
        foreach (char ch in value) SendMessageW(edit, 0x0102, new IntPtr(ch), new IntPtr(1)); // WM_CHAR
    }
    public static bool Click(IntPtr button) { return PostMessageW(button, 0x00f5, IntPtr.Zero, IntPtr.Zero); }
    public static IntPtr Owned(IntPtr owner, string title) {
        IntPtr w = IntPtr.Zero;
        while ((w = FindWindowEx(IntPtr.Zero, w, "#32770", title)) != IntPtr.Zero)
            if (GetWindow(w, 4) == owner && IsWindowVisible(w)) return w;
        return IntPtr.Zero;
    }
    public static IntPtr Prompt(IntPtr picker) { return Owned(picker, null); }
    public static void Close(IntPtr w) { PostMessageW(w, 0x10, IntPtr.Zero, IntPtr.Zero); }
}
'@


function Invoke-Element($Element) {
    $Element.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
}
function Open-Menu($App, $Window) {
    # Native dialog visibility can change before the UI thread consumes the result.
    $file = Wait-For $App {
        $trigger = Find-Control $Window 'File' ([System.Windows.Automation.ControlType]::Button)
        if ($trigger -and $trigger.Current.IsEnabled) { $trigger }
    } 'editor ready for a file command'
    $file.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
    Wait-For $App { Find-Control $Window 'File' ([System.Windows.Automation.ControlType]::Menu) } 'named File menu'
}
function Resolve-Changes($App, $Window, $Choice) {
    $dialog = Wait-For $App { Find-Control $Window 'Unsaved changes' } 'unsaved changes dialog'
    if (Find-Control $Window 'Draft') { throw 'Draft is accessible behind the confirmation' }
    Invoke-Element (Find-Control $dialog $Choice ([System.Windows.Automation.ControlType]::Button))
}
function Start-Picker($App, $Window, $Command, [switch]$DiscardChanges) {
    Write-Host "Selecting $Command from the editor File menu"
    $menu = Open-Menu $App $Window
    Invoke-Element (Wait-For $App { Find-Control $menu $Command ([System.Windows.Automation.ControlType]::MenuItem) } $Command)
    if ($DiscardChanges) { Resolve-Changes $App $Window 'Discard' }
    Wait-Picker $App $Window $Command
}
function Wait-Picker($App, $Window, $Command) {
    $owner = [IntPtr]::new($Window.Current.NativeWindowHandle)
    $hwnd = Wait-For $App {
        $w = [SilvanDialogWindow]::Owned($owner, $Command)
        if ($w -ne [IntPtr]::Zero) { $w }
    } "owned native $Command picker"
    [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
}
function Find-ById($Parent, [string]$Id, $type) {
    $condition = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::AutomationIdProperty, $Id)
    $typeCondition = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::ControlTypeProperty, $type)
    $condition = [System.Windows.Automation.AndCondition]::new($condition, $typeCondition)
    $Parent.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
}
function Choose-File($App, $Dialog, $Path, $Suggested = $null) {
    $handle = [IntPtr]::new($Dialog.Current.NativeWindowHandle)
    $field = Wait-For $App {
        $edit = [System.Windows.Automation.ControlType]::Edit
        $field = Find-ById $Dialog '1001' $edit
        if (!$field) { $field = Find-Control $Dialog 'File name:' $edit }
        $field
    } 'native file name field'
    $filename = $field.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
    if ($Suggested) {
        # The shell applies the suggested name after creating the edit control.
        Wait-For $App {
            [IO.Path]::GetFileNameWithoutExtension($filename.Current.Value) -eq [IO.Path]::GetFileNameWithoutExtension($Suggested)
        } 'shell to populate the suggested filename' | Out-Null
    }
    $field.SetFocus()
    if ($Suggested) {
        # Save As starts in the open note's folder. Edit its suggestion as a user would.
        $chosen = [IO.Path]::GetFileName($Path)
        $editHandle = [IntPtr]::new($field.Current.NativeWindowHandle)
        if ($editHandle -eq [IntPtr]::Zero) { throw 'Missing native filename edit handle' }
        [SilvanDialogWindow]::TypeName($editHandle, $chosen)
    } else {
        $chosen = $Path
        $filename.SetValue($chosen)
    }
    Wait-For $App { $filename.Current.Value -ceq $chosen } 'chosen filename in the native edit control' | Out-Null
    $confirm = Wait-For $App {
        # IDOK can be a split button. BM_CLICK follows the control's native notification path.
        $button = [SilvanDialogWindow]::GetDlgItem($handle, 1)
        if ($button -ne [IntPtr]::Zero -and [SilvanDialogWindow]::IsWindowEnabled($button)) { $button }
    } 'enabled native confirmation button'
    if (![SilvanDialogWindow]::Click($confirm)) { throw 'Failed to click the native confirmation button' }
    try {
        Wait-For $App { ![SilvanDialogWindow]::IsWindowVisible($handle) } 'native dialog to accept the chosen path' | Out-Null
    } catch {
        Write-Host "Picker still open. Filename field: $($filename.Current.Value)"
        $popup = [SilvanDialogWindow]::Prompt($handle)
        if ($popup -eq [IntPtr]::Zero) { $popup = [SilvanDialogWindow]::GetLastActivePopup($handle) }
        if ($popup -ne $handle -and $popup -ne [IntPtr]::Zero) {
            $message = [System.Windows.Automation.AutomationElement]::FromHandle($popup)
            Write-Host "Shell prompt: $($message.Current.Name)"
            $message.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition) |
                ForEach-Object { Write-Host "$($_.Current.ControlType.ProgrammaticName) $($_.Current.Name)" }
        }
        throw
    }
}

# Keep the disposable note inside the build directory on both developer and hosted desktops.
$fixtureRoot = (Resolve-Path -LiteralPath "$PSScriptRoot/../target").Path
$folder = [IO.Directory]::CreateDirectory((Join-Path $fixtureRoot ("silvan-note-" + [guid]::NewGuid())))
$source = Join-Path $folder.FullName 'original.txt'
$copy = Join-Path $folder.FullName 'copy.txt'
$original = "Field notes " + [char]0x05e9 + [char]0x05dc + [char]0x05d5 + [char]0x05dd
$edited = "$original revised"
try {
    [IO.File]::WriteAllText($source, $original, [Text.UTF8Encoding]::new($false))
    Invoke-UiaExample $Executable {
        param($demo)
        $editor = Wait-For $demo { Find-Window $demo 'Field notes' } 'editor'
        $preview = Wait-For $demo { Find-Window $demo 'Reading copy' } 'preview'
        $field = Wait-For $demo { Find-Control $editor 'Draft' ([System.Windows.Automation.ControlType]::Edit) } 'draft'
        $value = $field.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
        $before = $value.Current.Value
        $status = Wait-For $demo { Find-Control $preview 'Original draft' } 'preview status'
        $normalY = $status.Current.BoundingRectangle.Y
        $fileButton = Find-Control $editor 'File' ([System.Windows.Automation.ControlType]::Button)
        $save = Start-Picker $demo $editor 'Save'
        Invoke-Element (Find-Control $preview 'Change type size')
        Wait-For $demo { $status.Current.BoundingRectangle.Y -gt $normalY } 'preview redraw while picker is open' | Out-Null
        $dialogHwnd = [IntPtr]::new($save.Current.NativeWindowHandle)
        [SilvanDialogWindow]::Close($dialogHwnd)
        Wait-For $demo { ![SilvanDialogWindow]::IsWindowVisible($dialogHwnd) } 'native cancellation' | Out-Null
        Wait-For $demo { $fileButton.Current.IsEnabled -and $value.Current.Value -ceq $before } 'draft after cancel' | Out-Null
        Choose-File $demo (Start-Picker $demo $editor 'Open') $source
        Write-Host 'Reading the source note'
        Wait-For $demo { $value.Current.Value -eq $original } 'UTF-8 note from picker' | Out-Null
        $menu = Open-Menu $demo $editor
        $item = Find-Control $menu 'Save' ([System.Windows.Automation.ControlType]::MenuItem)
        if (!$item -or $item.Current.IsEnabled) { throw 'Save must be exposed as disabled for a clean note' }
        $value.SetValue($edited)
        Wait-For $demo { $value.Current.Value -ceq $edited } 'changed draft' | Out-Null
        Choose-File $demo (Start-Picker $demo $editor 'Save As') $copy $source
        Write-Host 'Saving the edited copy'
        Wait-For $demo { $fileButton.Current.IsEnabled } 'editor to complete Save As' | Out-Null
        if (![IO.File]::Exists($copy)) {
            $editor.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition) |
                ForEach-Object { Write-Host "$($_.Current.ControlType.ProgrammaticName) $($_.Current.Name)" }
            throw "Save As completed without the chosen file. Fixture directory contains: $([IO.Directory]::GetFiles($folder.FullName) -join ', ')"
        }
        if ([IO.File]::ReadAllText($copy) -cne $edited) { throw 'The chosen file differs from the edited UTF-8 draft.' }
        $value.SetValue('temporary unsaved text')
        Wait-For $demo { $value.Current.Value -ceq 'temporary unsaved text' } 'dirty draft' | Out-Null
        $owner = [IntPtr]::new($editor.Current.NativeWindowHandle)
        [SilvanDialogWindow]::Close($owner)
        [SilvanDialogWindow]::Close($owner)
        Wait-For $demo { Find-Control $editor 'Unsaved changes' } 'one close confirmation' | Out-Null
        Invoke-Element (Find-Control $preview 'Change type size')
        Wait-For $demo { $status.Current.BoundingRectangle.Y -eq $normalY } 'preview during confirmation' | Out-Null
        Resolve-Changes $demo $editor 'Cancel'
        $field = Wait-For $demo { Find-Control $editor 'Draft' ([System.Windows.Automation.ControlType]::Edit) } 'draft after canceling close'
        $value = $field.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
        if ($value.Current.Value -cne 'temporary unsaved text') { throw 'Cancel lost the draft' }
        Choose-File $demo (Start-Picker $demo $editor 'Open' -DiscardChanges) $copy
        Write-Host 'Reopening the edited copy'
        Wait-For $demo { $value.Current.Value -ceq $edited } 'reopened text' | Out-Null
        $picker = Start-Picker $demo $editor 'Open'
        $late = [IntPtr]::new($picker.Current.NativeWindowHandle)
        $owner = [IntPtr]::new($editor.Current.NativeWindowHandle)
        [SilvanDialogWindow]::Close($owner)
        Wait-For $demo { ![SilvanDialogWindow]::IsWindowVisible($owner) } 'retired editor' | Out-Null
        [SilvanDialogWindow]::Close($late)
        Wait-For $demo { ![SilvanDialogWindow]::IsWindowVisible($late) } 'dismissed late picker' | Out-Null
        Invoke-Element (Find-Control $preview 'Change type size')
        Wait-For $demo { $status.Current.BoundingRectangle.Y -gt $normalY } 'preview redraw after late dismissal' | Out-Null
        Write-Output 'Verified owned Open, Save and Save As, UTF-8 round trip, cancellation, accessible File menu, late dismissal and surviving preview.'
    }
    Invoke-UiaExample $Executable {
        param($demo)
        $editor = Wait-For $demo { Find-Window $demo 'Field notes' } 'editor'
        $preview = Wait-For $demo { Find-Window $demo 'Reading copy' } 'preview'
        $owner = [IntPtr]::new($editor.Current.NativeWindowHandle)
        $other = [IntPtr]::new($preview.Current.NativeWindowHandle)
        [SilvanDialogWindow]::Close($other)
        Wait-For $demo { ![SilvanDialogWindow]::IsWindowVisible($other) } 'preview to close first' | Out-Null
        $field = Wait-For $demo { Find-Control $editor 'Draft' ([System.Windows.Automation.ControlType]::Edit) } 'draft'
        $value = $field.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
        $value.SetValue('unsaved')
        Wait-For $demo { $value.Current.Value -ceq 'unsaved' } 'edited scratch note' | Out-Null
        [SilvanDialogWindow]::Close($owner)
        Resolve-Changes $demo $editor 'Save'
        $picker = Wait-Picker $demo $editor 'Save'
        [SilvanDialogWindow]::Close([IntPtr]::new($picker.Current.NativeWindowHandle))
        Wait-For $demo {
            $draft = Find-Control $editor 'Draft' ([System.Windows.Automation.ControlType]::Edit)
            $draft -and $draft.Current.HasKeyboardFocus -and
                $draft.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value -ceq 'unsaved'
        } 'focus and draft after canceling the deferred save' | Out-Null
        Choose-File $demo (Start-Picker $demo $editor 'Open' -DiscardChanges) $source
        $field = Wait-For $demo { Find-Control $editor 'Draft' ([System.Windows.Automation.ControlType]::Edit) } 'opened draft'
        $value = $field.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
        Wait-For $demo { $value.Current.Value -ceq $original } 'named note' | Out-Null
        $value.SetValue($edited)
        Wait-For $demo { $value.Current.Value -ceq $edited } 'final edit' | Out-Null
        [SilvanDialogWindow]::Close($owner)
        Resolve-Changes $demo $editor 'Save'
        if (!$demo.WaitForExit(15000) -or $demo.ExitCode -ne 0) { throw 'Save failed to close the editor' }
        if ([IO.File]::ReadAllText($source) -cne $edited) { throw 'Close lost the final edit' }
        Write-Output 'Verified preview-first shutdown, canceled deferred save and successful save before close.'
    }
} finally {
    foreach ($path in @($source, $copy)) { if ([IO.File]::Exists($path)) { [IO.File]::Delete($path) } }
    if (![IO.Directory]::GetFileSystemEntries($folder.FullName).Length) { $folder.Delete() }
}
