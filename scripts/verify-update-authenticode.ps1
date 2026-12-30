[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][string]$Artifact,
    [Parameter(Mandatory=$true)][ValidatePattern('^[0-9a-f]{64}$')][string]$ExpectedCertificateSha256
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
try {
    $item = Get-Item -LiteralPath $Artifact -Force
    if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $item.Extension -cne '.exe') {
        throw 'Expected a regular Windows installer file'
    }
    $sig = Get-AuthenticodeSignature -LiteralPath $item.FullName
    if ($sig.Status -ne [System.Management.Automation.SignatureStatus]::Valid -or $null -eq $sig.SignerCertificate) {
        throw 'Authenticode signature is not OS trusted'
    }
    # Public certificate pin enrolled out-of-band, not taken from manifest.
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $actual = ([BitConverter]::ToString($sha.ComputeHash($sig.SignerCertificate.RawData))).Replace('-','').ToLowerInvariant()
    } finally { $sha.Dispose() }
    if ($actual -cne $ExpectedCertificateSha256) { throw 'Publisher certificate pin mismatch' }
    if ($null -eq $sig.TimeStamperCertificate) { throw 'Trusted timestamp missing' }
    Write-Output 'OS_SIGNATURE_VALID'
    exit 0
} catch {
    Write-Error -ErrorAction Continue $_
    exit 1
}
