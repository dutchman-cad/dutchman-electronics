# Pictures of the wizard pages: English light, English dark and German. A page that cannot be
# captured is written to screenshots.txt; the install checks, not this script, fail the build.
param([Parameter(Mandatory)][string]$Installer, [Parameter(Mandatory)][string]$Output)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Output | Out-Null
$Output = (Resolve-Path $Output).Path
$report = Join-Path $Output 'screenshots.txt'
Set-Content $report 'Wizard pictures:'
$theme = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
$looks = @(
    @{ Name = 'english-light'; Language = 'english'; Light = 1 },
    @{ Name = 'english-dark'; Language = 'english'; Light = 0 },
    @{ Name = 'german'; Language = 'german'; Light = 1 }
)
$previousUser = $env:DUTCHMAN_USER_DIR
$previousLight = $null
try {
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
    Add-Type -TypeDefinition @'
using System.Runtime.InteropServices;
public static class Mouse {
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint x, uint y, uint data, System.UIntPtr extra);
    public static void Click(int x, int y) {
        SetCursorPos(x, y);
        mouse_event(2, 0, 0, 0, System.UIntPtr.Zero);
        mouse_event(4, 0, 0, 0, System.UIntPtr.Zero);
    }
}
'@
    if (![Environment]::UserInteractive) { throw 'No interactive desktop.' }
    if (!(Test-Path $theme)) { New-Item -Path $theme -Force | Out-Null }
    $previousLight = (Get-ItemProperty $theme).AppsUseLightTheme

    # Finds a control by its label, ignoring the key mark and the arrows of Next.
    function Find([string[]]$Names) {
        $all = $script:window.FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition)
        foreach ($element in $all) {
            $label = ($element.Current.Name -replace '[&<>]', '').Trim()
            if ($Names -contains $label) { return $element }
        }
        return $null
    }
    # The wizard's own buttons offer no scripted press, so the mouse does it.
    function Click([string[]]$Names) {
        $element = Find $Names
        if (!$element) { throw "Wizard control unavailable: $($Names -join ' or ')" }
        $rect = $element.Current.BoundingRectangle
        [Mouse]::Click([int]($rect.X + [Math]::Min(20, $rect.Width / 2)), [int]($rect.Y + $rect.Height / 2))
        Start-Sleep -Milliseconds 500
    }
    function Capture([string]$Name) {
        $rect = $script:window.Current.BoundingRectangle
        if ($rect.Width -le 0 -or $rect.Height -le 0) { throw 'The wizard window is not visible.' }
        $bitmap = New-Object Drawing.Bitmap([int]$rect.Width, [int]$rect.Height)
        $graphics = [Drawing.Graphics]::FromImage($bitmap)
        try {
            $graphics.CopyFromScreen([int]$rect.X, [int]$rect.Y, 0, 0, $bitmap.Size)
            $bitmap.Save((Join-Path $Output "$($look.Name)-$Name.png"), [Drawing.Imaging.ImageFormat]::Png)
        } finally { $graphics.Dispose(); $bitmap.Dispose() }
    }

    foreach ($look in $looks) {
        $app = Join-Path $Output "app-$($look.Name)"
        try {
            Set-ItemProperty $theme -Name AppsUseLightTheme -Value $look.Light -Type DWord
            $env:DUTCHMAN_USER_DIR = Join-Path $Output "user-$($look.Name)"
            Start-Process -FilePath $Installer -ArgumentList @('/SP-', "/LANG=$($look.Language)", "/DIR=`"$app`"", "/LOG=`"$Output\wizard-$($look.Name).log`"") | Out-Null
            $root = [Windows.Automation.AutomationElement]::RootElement
            $condition = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ClassNameProperty, 'TWizardForm')
            $deadline = [DateTime]::UtcNow.AddSeconds(30)
            $script:window = $null
            while (!$script:window -and [DateTime]::UtcNow -lt $deadline) {
                $script:window = $root.FindFirst([Windows.Automation.TreeScope]::Children, $condition)
                if (!$script:window) { Start-Sleep -Milliseconds 200 }
            }
            if (!$script:window) { throw 'The wizard is not available on the runner desktop.' }
            Start-Sleep -Seconds 1
            Capture '1-welcome'
            Click 'Next', 'Weiter'
            Capture '2-license'
            Click 'I accept the agreement', 'Ich akzeptiere die Vereinbarung'
            Click 'Next', 'Weiter'
            Capture '3-ready'
            Click 'Install', 'Installieren'
            $deadline = [DateTime]::UtcNow.AddSeconds(60)
            $finish = $null
            while (!$finish -and [DateTime]::UtcNow -lt $deadline) {
                $finish = Find 'Finish', 'Fertigstellen'
                if (!$finish) { Start-Sleep -Milliseconds 300 }
            }
            if (!$finish) { throw 'The installer did not reach the finish page.' }
            Capture '4-finished'
            Click 'Finish', 'Fertigstellen'
            # With Dutchman installed, "Open Dutchman now" is ticked. A build machine has no graphics
            # card, so the app may close again: what counts is that Finish started it.
            if (Test-Path "$env:LOCALAPPDATA\Programs\Dutchman\dutchman-gui.exe") {
                $deadline = [DateTime]::UtcNow.AddSeconds(10)
                $opened = $null
                while (!$opened -and [DateTime]::UtcNow -lt $deadline) {
                    $opened = Get-Process dutchman-gui -ErrorAction SilentlyContinue | Select-Object -First 1
                    if (!$opened) { Start-Sleep -Milliseconds 20 }
                }
                if ($opened) {
                    Add-Content $report "$($look.Name): Finish opened Dutchman"
                } else {
                    # It may have closed again at once. Setup's log says whether it was started;
                    # starting it here says how it ends on this machine.
                    $log = Get-Content "$Output\wizard-$($look.Name).log" | Select-String 'dutchman-gui|Run entry|CreateProcess|ShellExecute|Process exit'
                    Add-Content $report "$($look.Name): Dutchman was not seen after Finish. Setup's log: $($log -join ' / ')"
                    $opened = Start-Process "$env:LOCALAPPDATA\Programs\Dutchman\dutchman-gui.exe" -PassThru -RedirectStandardError "$Output\dutchman-$($look.Name).log"
                    $null = $opened.Handle # keeps the exit code readable
                }
                $end = if ($opened.WaitForExit(15000)) { "closed by itself with $($opened.ExitCode)" } else { 'still open after 15 seconds' }
                Add-Content $report "$($look.Name): Dutchman $end"
                $screen = [Windows.Forms.Screen]::PrimaryScreen.Bounds
                $bitmap = New-Object Drawing.Bitmap($screen.Width, $screen.Height)
                $graphics = [Drawing.Graphics]::FromImage($bitmap)
                try {
                    $graphics.CopyFromScreen(0, 0, 0, 0, $bitmap.Size)
                    $bitmap.Save((Join-Path $Output "$($look.Name)-5-dutchman.png"), [Drawing.Imaging.ImageFormat]::Png)
                } finally { $graphics.Dispose(); $bitmap.Dispose() }
            }
            Add-Content $report "$($look.Name): captured; inspect the pictures."
        } catch {
            Add-Content $report "$($look.Name): unavailable or incomplete: $($_.Exception.Message)"
            Write-Host "::warning::Wizard pictures $($look.Name): $($_.Exception.Message)"
        } finally {
            # Close a wizard that is still open, then remove this scratch installation.
            Get-Process | Where-Object { $_.ProcessName -like 'dutchman-electronics-*-windows-setup*' -or $_.ProcessName -eq 'dutchman-gui' } | Stop-Process -ErrorAction SilentlyContinue
            Start-Sleep -Seconds 1
            if (Test-Path "$app\unins000.exe") {
                & "$PSScriptRoot/uninstall.ps1" -Program "$app\unins000.exe" -Log (Join-Path $Output "uninstall-$($look.Name).log")
            }
        }
    }
} catch {
    Add-Content $report "Wizard pictures unavailable on this runner: $($_.Exception.Message)"
    Write-Host "::warning::Wizard pictures unavailable: $($_.Exception.Message)"
} finally {
    $env:DUTCHMAN_USER_DIR = $previousUser
    if ($null -ne $previousLight) { Set-ItemProperty $theme -Name AppsUseLightTheme -Value $previousLight -Type DWord }
    elseif (Test-Path $theme) { Remove-ItemProperty $theme -Name AppsUseLightTheme -ErrorAction SilentlyContinue }
}
