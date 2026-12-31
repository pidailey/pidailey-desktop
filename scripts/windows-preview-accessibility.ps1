# Bounded by parent process watchdog. Only inspect the already verified
# disposable app window. No click/login, no account details, no screenshot.
param([Parameter(Mandatory=$true)][long]$WindowHandle)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$root=[System.Windows.Automation.AutomationElement]::FromHandle([IntPtr]$WindowHandle)
if ($null -eq $root -or $root.Current.Name -ne 'Pidailey' -or $root.Current.IsOffscreen) { exit 2 }
$elements=$root.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
if ($elements.Count -lt 1 -or $elements.Count -gt 10000) { exit 2 }
$text=@()
foreach($element in $elements) {
    try {
        $rect=$element.Current.BoundingRectangle
        if (!$element.Current.IsOffscreen -and $rect.Width -gt 0 -and $rect.Height -gt 0 -and $element.Current.Name) {
            $text += [string]$element.Current.Name
        }
    } catch [System.Windows.Automation.ElementNotAvailableException] { exit 2 }
}
$visible=($text -join ' ') -replace '\s+',' '
if ($visible -match '(?i)Sign in to Pidailey' -and
    $visible -match '(?i)Authenticate securely in your browser' -and
    $visible -notmatch '(?i)Local runs|Create run|Server workspace|Verify your session|Workspace unavailable') {
    exit 0
}
# Accessibility not available or marker not present is never success.
exit 2
