# Source-only candidate: run only in exact disposable GitHub-hosted Windows job.
# No real account authentication or credential reuse. Never change global
# network policy or disable Windows security. No interactive desktop -> fail.
param([Parameter(Mandatory=$true)][string]$Installer)
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
function Require([bool]$Condition,[string]$Message){if(!$Condition){throw $Message}}
Require ($env:GITHUB_ACTIONS -eq 'true' -and $env:RUNNER_OS -eq 'Windows' -and
    $env:RUNNER_ENVIRONMENT -eq 'github-hosted' -and $env:GITHUB_REPOSITORY -eq 'pidailey/pidailey-desktop' -and
    $env:GITHUB_REPOSITORY_ID -eq '1518476337' -and $env:GITHUB_REF -eq 'refs/heads/main') 'Expected isolated hosted main-branch Windows CI'
$sourceResult = @(& python -B (Join-Path $PSScriptRoot 'verify-smoke-source.py'))
Require ($LASTEXITCODE -eq 0 -and $sourceResult.Count -eq 1) 'Verified build source unavailable'
$buildSource = $sourceResult[0]
Require ([System.IO.Path]::IsPathRooted($buildSource) -and (Test-Path -LiteralPath $buildSource -PathType Container)) 'Verified build source directory missing'
$installerPath=(Get-Item -LiteralPath $Installer).FullName
$artifactDir=Join-Path $env:RUNNER_TEMP 'pidailey-verified-windows'
Require ((Split-Path -Parent $installerPath) -ieq $artifactDir -and (Split-Path -Leaf $installerPath) -match '^Pidailey_[0-9]+\.[0-9]+\.[0-9]+_x64-setup\.exe$') 'Expected exact verified NSIS artifact path'
# Verify the extracted manifest again before copying anything. The previous
# step independently verified artifact ZIP digest and full commit provenance.
$manifest=Get-Content -LiteralPath (Join-Path $artifactDir 'SHA256SUMS.txt')
Require (@($manifest).Count -eq 1 -and $manifest -cmatch '^([0-9a-f]{64})  (Pidailey_[0-9]+\.[0-9]+\.[0-9]+_x64-setup\.exe)$') 'Invalid installer checksum manifest'
$expectedHash=$Matches[1]; $expectedName=$Matches[2]
Require ((Split-Path -Leaf $installerPath) -ceq $expectedName -and
    (Get-FileHash -LiteralPath $installerPath -Algorithm SHA256).Hash.ToLowerInvariant() -ceq $expectedHash) 'Installer checksum mismatch'
$identity=[Security.Principal.WindowsIdentity]::GetCurrent()
Require ((New-Object Security.Principal.WindowsPrincipal($identity)).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) 'Hosted admin needed for disposable local profile'
Require ([Environment]::UserInteractive -and (Get-Process -Id $PID).SessionId -gt 0) 'Hosted runner has no interactive Windows session; native visual smoke not verified'
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class PidaileySmokeNative {
 [StructLayout(LayoutKind.Sequential)] struct RECT {public int Left,Top,Right,Bottom;}
 delegate bool Callback(IntPtr hwnd,IntPtr arg);
 [DllImport("user32.dll")] static extern IntPtr OpenInputDesktop(uint flags,bool inherit,uint access);
 [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr desktop);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern bool GetUserObjectInformation(IntPtr h,int index,StringBuilder value,int length,out int needed);
 [DllImport("user32.dll")] static extern bool EnumWindows(Callback cb,IntPtr l);
 [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint id);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h,StringBuilder text,int n);
 [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h,out RECT r);
 [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h,uint msg,IntPtr w,IntPtr l);
 [DllImport("kernel32.dll",SetLastError=true)] static extern uint GetProcessId(IntPtr h);
 [DllImport("kernel32.dll",SetLastError=true)] static extern uint WaitForSingleObject(IntPtr h,uint ms);
 [DllImport("kernel32.dll",SetLastError=true)] [return: MarshalAs(UnmanagedType.Bool)] static extern bool GetExitCodeProcess(IntPtr h,out uint code);
 public static bool MatchesProcess(IntPtr h,uint pid){return h!=IntPtr.Zero&&GetProcessId(h)==pid;}
 public static uint WaitExit(IntPtr h,uint pid,uint ms){
  if(!MatchesProcess(h,pid))throw new InvalidOperationException("Unexpected process handle");
  uint wait=WaitForSingleObject(h,ms);
  if(wait==258)throw new TimeoutException("Exact process wait timed out");
  if(wait!=0)throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
  uint code;if(!GetExitCodeProcess(h,out code))throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
  return code;
 }
 public static bool Interactive() {
  IntPtr d=OpenInputDesktop(0,false,1);
  if(d==IntPtr.Zero)return false;
  try { int n; var name=new StringBuilder(256);return GetUserObjectInformation(d,2,name,name.Capacity*2,out n)&&name.ToString()=="Default"; }
  finally{CloseDesktop(d);}
 }
 public static long[] Windows(uint pid,bool fullOnly) {
  var found=new List<long>();
  EnumWindows((h,a)=>{uint id;GetWindowThreadProcessId(h,out id);if(id!=pid||!IsWindowVisible(h)||IsIconic(h))return true;
    var text=new StringBuilder(256);GetWindowText(h,text,text.Capacity);if(!text.ToString().StartsWith("Pidailey",StringComparison.Ordinal))return true;
    RECT r;if(fullOnly&&(text.ToString()!="Pidailey"||!GetWindowRect(h,out r)||r.Right-r.Left<900||r.Bottom-r.Top<600))return true;
    found.Add(h.ToInt64());return true;},IntPtr.Zero);
  return found.ToArray();
 }
 public static bool RequestClose(long hwnd,uint pid){var h=new IntPtr(hwnd);uint owner;GetWindowThreadProcessId(h,out owner);return owner==pid&&PostMessage(h,0x0010,IntPtr.Zero,IntPtr.Zero);}
}
'@
Require ([PidaileySmokeNative]::Interactive()) 'No accessible interactive Default desktop; visual smoke cannot be verified'
# Installer's WebView2 bootstrapper can acquire network dependencies; require
# already installed machine runtime, not an unreviewed online install.
$wvRoot=Join-Path ${env:ProgramFiles(x86)} 'Microsoft\EdgeWebView\Application'
Require (Test-Path -LiteralPath $wvRoot -PathType Container) 'Machine WebView2 runtime missing on runner'
$wv=@(Get-ChildItem -LiteralPath $wvRoot -Directory | Where-Object Name -match '^\d+\.\d+\.\d+\.\d+$' | ForEach-Object { Join-Path $_.FullName 'msedgewebview2.exe' } | Where-Object {Test-Path -LiteralPath $_ -PathType Leaf})
Require ($wv.Count -ge 1) 'Machine WebView2 executable missing'
# The exact current-user Tauri NSIS bundle looks for machine WebView2's
# EdgeUpdate client version in this registry view before considering download.
# A directory by itself is not enough proof of a usable offline prerequisite.
$wvRegistry='HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
$wvVersion=Get-ItemPropertyValue -LiteralPath $wvRegistry -Name pv -ErrorAction SilentlyContinue
Require ($null -ne $wvVersion -and $wvVersion -match '^\d+\.\d+\.\d+\.\d+$' -and [version]$wvVersion -gt [version]'0.0.0.0') 'Machine WebView2 registration is missing or invalid; offline installer dependency unverified'
Require (Test-Path -LiteralPath (Join-Path (Join-Path $wvRoot $wvVersion) 'msedgewebview2.exe') -PathType Leaf) 'Registered machine WebView2 executable missing'
Write-Host ('Machine WebView2 registered version: ' + $wvVersion)

Require (@(Get-NetFirewallProfile | Where-Object Enabled -ne 'True').Count -eq 0) 'Firewall profiles must already be active; do not alter global defaults'
$id=[Guid]::NewGuid().ToString('N');$user='pdsmk'+$id.Substring(0,12)
$root=Join-Path $env:ProgramData ('PidaileySmoke-'+$id)
$installDir=Join-Path $root 'app';$copy=Join-Path $root $expectedName
$rule='PidaileySmoke-'+$id;$ruleCreated=$false;$accountCreated=$false;$rootCreated=$false
$sid=$null;$credential=$null;$password=$null;$app=$null;$setup=$null;$uninstaller=$null;$helper=$null
$cleaned=$true;$passed=$false
function RunOwned([string]$Phase,[string]$File,[string[]]$Arguments,[int]$Timeout){
    Require ($Phase -in @('setup','stdlib','app','uninstall','cleanup-uninstall')) 'Unexpected operation phase'
    Write-Host ('Starting disposable phase: ' + $Phase)
    # Use new dummy profile and machine default environment; never pass CI
    # token, account data, credentials or proof through argument or env.
    # Start-Process rejects an explicitly empty ArgumentList. The default
    # app launch must actually contain zero arguments, not a placeholder.
    $params=@{FilePath=$File;WorkingDirectory=$root;Credential=$credential;LoadUserProfile=$true;UseNewEnvironment=$true;PassThru=$true}
    if (@($Arguments).Count -gt 0) { $params.ArgumentList=$Arguments }
    else { Require ($Phase -eq 'app') 'Only normal app launch may omit arguments' }
    $p=Start-Process @params
    # Retain the exact live .NET process handle immediately; the wrapper's
    # ExitCode can remain null for alternate-credential children. Never
    # reopen a PID after exit or infer success from installed files.
    $h=$p.Handle
    Require ([PidaileySmokeNative]::MatchesProcess($h,[uint32]$p.Id)) 'Exact process handle unavailable'
    $p | Add-Member -NotePropertyName SmokeHandle -NotePropertyValue $h

    $cim=Get-CimInstance Win32_Process -Filter "ProcessId=$($p.Id)" -ErrorAction SilentlyContinue
    if ($null -ne $cim) {
        $owner=Invoke-CimMethod -InputObject $cim -MethodName GetOwnerSid
        Require ($owner.ReturnValue -eq 0 -and $owner.Sid -eq $sid) 'Expected disposable-user child process'
    } elseif ($Timeout -eq 0 -or !$p.HasExited) { throw 'Unable to verify process owner' }
    if ($Timeout -gt 0) {
        try {
            $exitCode=[PidaileySmokeNative]::WaitExit($p.SmokeHandle,[uint32]$p.Id,[uint32]($Timeout*1000))
        } catch {
            # Preserve the exact process identity; a wait/status failure
            # remains unverified. Cleanup never kills unrelated processes.
            if (!$p.HasExited) {$p.Kill()}
            throw
        }
        $p | Add-Member -NotePropertyName SmokeExitCode -NotePropertyValue $exitCode
        Write-Host ('Disposable phase ' + $Phase + ' returned exit code ' + $exitCode)
        if ($exitCode -ne 0 -and $Phase -eq 'setup') {
            $profiles=@(Get-CimInstance Win32_UserProfile -Filter "SID='$sid'" -ErrorAction SilentlyContinue)
            Write-Host ('Diagnostic: installed executable=' + (Test-Path -LiteralPath (Join-Path $installDir 'pidailey-desktop.exe') -PathType Leaf) + '; uninstaller=' + (Test-Path -LiteralPath (Join-Path $installDir 'uninstall.exe') -PathType Leaf) + '; disposable profile exists=' + ($profiles.Count -eq 1))
        }
        Require ($exitCode -eq 0) ('Disposable phase failed: ' + $Phase)
    }
    return $p
}
function RemoveSmokeTree([string]$Path){
    # Do not recursively traverse any reparse point. Even in a disposable
    # path, a malformed install must never cause cleanup outside the tree.
    $item=Get-Item -LiteralPath $Path -Force
    Require (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -eq 0) 'Unexpected reparse point in disposable staging; leave VM cleanup'
    if($item.PSIsContainer){
        foreach($child in @(Get-ChildItem -LiteralPath $Path -Force)){RemoveSmokeTree $child.FullName}
    }
    Remove-Item -LiteralPath $Path -Force
}
function StopOwnedProcess($Process){
    if ($null -ne $Process) { try { if(!$Process.HasExited){$Process.Kill();$null=$Process.WaitForExit(5000)} } catch { $script:cleaned=$false } }
}
try {
    Require (!(Get-LocalUser -Name $user -ErrorAction SilentlyContinue) -and !(Test-Path -LiteralPath $root)) 'Disposable test account/path collision'
    # A local random disposable credential is never logged or sent elsewhere.
    $password=ConvertTo-SecureString (([Guid]::NewGuid().ToString('N'))+'aA1!') -AsPlainText -Force
    $account=New-LocalUser -Name $user -Password $password -Description 'Pidailey hosted installer smoke'
    $sid=$account.SID.Value;$accountCreated=$true
    Require ($sid -match '^S-1-5-21-\d+-\d+-\d+-\d+$' -and $sid -ne $identity.User.Value) 'Unexpected synthetic user SID'
    $credential=New-Object Management.Automation.PSCredential("$env:COMPUTERNAME\$user",$password)
    Require (@(Get-LocalGroupMember -SID 'S-1-5-32-544' | Where-Object {$_.SID.Value -eq $sid}).Count -eq 0) 'Disposable user must not be administrator'
    Require (@(Get-CimInstance Win32_UserProfile -Filter "SID='$sid'").Count -eq 0) 'Disposable profile already exists'
    $null=New-Item -ItemType Directory -Path $root;$rootCreated=$true
    # Restricted ephemeral staging only. Grant disposable user rights to this
    # path and retain SYSTEM/admin cleanup access; no change elsewhere.
    & icacls.exe $root /inheritance:r /grant:r '*S-1-5-18:(OI)(CI)F' '*S-1-5-32-544:(OI)(CI)F' "*${sid}:(OI)(CI)M" | Out-Null
    Require ($LASTEXITCODE -eq 0) 'Disposable staging ACL unavailable'
    Copy-Item -LiteralPath $installerPath -Destination $copy
    Require ((Get-FileHash -LiteralPath $copy -Algorithm SHA256).Hash.ToLowerInvariant() -ceq $expectedHash) 'Copied installer hash mismatch'
    # Scope rule to disposable SID only, never entire hosted machine.
    $sddl="D:(A;;CC;;;$sid)"
    $null=New-NetFirewallRule -Name $rule -DisplayName $rule -Profile Any -Direction Outbound -Action Block -Enabled True -LocalUser $sddl
    $ruleCreated=$true
    $active=Get-NetFirewallRule -PolicyStore ActiveStore -Name $rule
    $security=Get-NetFirewallSecurityFilter -AssociatedNetFirewallRule $active
    Require ($active.Enabled -eq 'True' -and $active.Action -eq 'Block' -and $active.Direction -eq 'Outbound' -and $security.LocalUser -eq $sddl) 'Disposable-user outbound block not active'
    # Current-user NSIS install into this exact disposable path. /D= last,
    # and generated ProgramData staging path has no spaces.
    Require ($installDir -match '^[A-Za-z]:\\[A-Za-z0-9._\\-]+$') 'Unexpected NSIS install path'
    $setup=RunOwned 'setup' $copy @('/S',"/D=$installDir") 180
    $appExe=Join-Path $installDir 'pidailey-desktop.exe'
    $uninstallExe=Join-Path $installDir 'uninstall.exe'
    Require ((Test-Path -LiteralPath $appExe -PathType Leaf) -and (Test-Path -LiteralPath $uninstallExe -PathType Leaf)) 'Exact installed executable/uninstaller missing'
    # Verify installed resource bytes from the exact matching source commit;
    # no user-selected interpreter or provider connection. Only then run the
    # fixed isolated stdlib smoke under the disposable blocked-network SID.
    Require ($env:GITHUB_SHA -cmatch '^[0-9a-f]{40}$' -and $env:EXPECTED_SHA -cmatch '^[0-9a-f]{40}$') 'Installed resource pins require verified source commit'
    $sourceHead = (git -C $buildSource rev-parse HEAD)
    Require ($LASTEXITCODE -eq 0 -and $sourceHead -ceq $env:EXPECTED_SHA) 'Resource pin checkout mismatch'
    $resourceVerifier = Join-Path $buildSource 'scripts\verify-bundled-resources.py'
    & python -B $resourceVerifier --platform windows --resource-root $installDir
    Require ($LASTEXITCODE -eq 0) 'Installed Tauri resource closure mismatch'
    $python = Join-Path $installDir 'windows-python\python.exe'
    $testCode = '"import sys,sqlite3,ctypes; assert sys.version_info[:3]==(3,13,17); assert sys.flags.isolated and sys.flags.no_site; assert sqlite3.connect('':memory:'').execute(''select 1'').fetchone()==(1,); assert ctypes.sizeof(ctypes.c_void_p)==8"'
    $runtimeTest=RunOwned 'stdlib' $python @('-I','-B','-c',$testCode) 30
    Require ($runtimeTest.SmokeExitCode -eq 0) 'Installed Python runtime smoke failed'
    Write-Host 'Installed exact Windows resource closure and offline embedded Python stdlib SQLite/ctypes verified'
    $profile=@(Get-CimInstance Win32_UserProfile -Filter "SID='$sid'")
    Require ($profile.Count -eq 1 -and !$profile[0].Special) 'Disposable local profile not created'
    $app=RunOwned 'app' $appExe @() 0
    Require (!$app.HasExited -and $app.SessionId -eq (Get-Process -Id $PID).SessionId) 'App not in same interactive test desktop'
    $window=0L
    for($i=0;$i -lt 50;$i++){
        Require (!$app.HasExited) 'Installed app exited before visible workspace'
        $full=@([PidaileySmokeNative]::Windows([uint32]$app.Id,$true))
        if($full.Count -eq 1){$window=$full[0];break}
        Start-Sleep -Seconds 1
    }
    Require ($window -ne 0) 'No visible full-size bundled Pidailey window (a splash is not success)'
    # UI Automation may be absent on noninteractive hosted runners. Use
    # separate bounded helper so UIA provider hang cannot block cleanup.
    $checker=Join-Path $PSScriptRoot 'windows-preview-accessibility.ps1'
    $shown=$false
    for($i=0;$i -lt 6;$i++){
        $helper=Start-Process -FilePath "$PSHOME\powershell.exe" -ArgumentList @('-NoProfile','-NonInteractive','-File',"`"$checker`"",'-WindowHandle',"$window") -PassThru -WindowStyle Hidden
        $helperHandle=$helper.Handle
        Require ([PidaileySmokeNative]::MatchesProcess($helperHandle,[uint32]$helper.Id)) 'Exact accessibility helper handle unavailable'
        try {$helperExit=[PidaileySmokeNative]::WaitExit($helperHandle,[uint32]$helper.Id,15000)}
        catch {StopOwnedProcess $helper;throw 'Windows accessibility provider exit unverified'}
        if ($helperExit -eq 0){$shown=$true;break}
        Start-Sleep -Seconds 1
    }
    Require ($shown) 'Visible signed-out bundled workspace accessibility markers unavailable; visual state not verified'
    $visible=@([PidaileySmokeNative]::Windows([uint32]$app.Id,$false))
    Require ($visible.Count -eq 1 -and $visible[0] -eq $window) 'Unexpected visible Pidailey splash or ordinary window'
    Require ([PidaileySmokeNative]::RequestClose($window,[uint32]$app.Id)) 'Normal window close failed'
    $appExit=[PidaileySmokeNative]::WaitExit($app.SmokeHandle,[uint32]$app.Id,20000)
    Require ($appExit -eq 0) 'Normal installed app exit did not return zero'
    Write-Host 'Installed workspace normal close returned exit code 0'
    $uninstaller=RunOwned 'uninstall' $uninstallExe @('/S') 180
    # NSIS uninstallers may return from a wrapper before the copied
    # uninstaller completes; require actual disappearance, bounded wait.
    for($i=0;$i -lt 15 -and (Test-Path -LiteralPath $appExe);$i++){Start-Sleep -Seconds 1}
    Require (!(Test-Path -LiteralPath $appExe)) 'Uninstall did not remove installed executable'
    $passed=$true
} finally {
    # Clean only processes and artifacts created by this test; failures never
    # count as visual success. Hosted VM itself is ephemeral.
    foreach($p in @($helper,$app,$setup,$uninstaller)){StopOwnedProcess $p}
    if($rootCreated -and $credential -and (Test-Path -LiteralPath (Join-Path $installDir 'uninstall.exe') -PathType Leaf)) {
        try { $null=RunOwned 'cleanup-uninstall' (Join-Path $installDir 'uninstall.exe') @('/S') 60 } catch { $cleaned=$false }
    }
    if($accountCreated){
        # Stop residue only if its owner SID is exactly the short-lived local user.
        foreach($p in Get-CimInstance Win32_Process){
            try {$o=Invoke-CimMethod -InputObject $p -MethodName GetOwnerSid -ErrorAction Stop;if($o.ReturnValue -eq 0 -and $o.Sid -eq $sid){$null=Invoke-CimMethod -InputObject $p -MethodName Terminate}} catch {}
        }
        for($i=0;$i -lt 10;$i++){
            $profiles=@(Get-CimInstance Win32_UserProfile -Filter "SID='$sid'")
            if($profiles.Count -eq 0){break}
            if($profiles.Count -eq 1 -and !$profiles[0].Special -and !$profiles[0].Loaded){try{$profiles[0]|Remove-CimInstance;break}catch{}}
            Start-Sleep -Seconds 1
        }
        if(@(Get-CimInstance Win32_UserProfile -Filter "SID='$sid'").Count -ne 0){$cleaned=$false}
        try {Remove-LocalUser -SID $sid} catch {$cleaned=$false}
    }
    if($ruleCreated){try{Remove-NetFirewallRule -Name $rule}catch{$cleaned=$false}}
    if($rootCreated){try{RemoveSmokeTree $root}catch{$cleaned=$false}}
    if($password){$password.Dispose()}
}
Require ($cleaned -and $passed) 'Installed Windows smoke or disposable cleanup did not complete'
Write-Host 'Exact Windows NSIS installed; visible signed-out bundled workspace accessibility verified; normal close exited 0; uninstall and disposable cleanup complete. No account authentication tested.'
