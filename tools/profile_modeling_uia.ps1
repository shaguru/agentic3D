param([Parameter(Mandatory=$true)][int64]$Hwnd)
# Read the editor's AccessKit tree. Input is dispatched separately, using Win32
# ownership checks; UIA Invoke/ValuePattern is never used to actuate controls.
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName UIAutomationClient
$root = [System.Windows.Automation.AutomationElement]::FromHandle([IntPtr]$Hwnd)
$rows = foreach ($node in $root.FindAll(4, [System.Windows.Automation.Condition]::TrueCondition)) {
    $c = $node.Current
    $b = $c.BoundingRectangle
    if (!$b.IsEmpty) {
        [pscustomobject]@{name=$c.Name;role=$c.ControlType.ProgrammaticName.Split('.')[-1];enabled=$c.IsEnabled;off=$c.IsOffscreen;rect=@($b.X,$b.Y,$b.Width,$b.Height)}
    }
}
ConvertTo-Json -InputObject @($rows) -Compress
