# Creates the self-signed certificate that signs the sparse package (once per machine).
# The private key stays in your user certificate store and native/packaging/cert/ (git-ignored).
param([string]$Password = "keby-dev")
$ErrorActionPreference = "Stop"
$subject = "CN=Keby Island Dev" # must equal Publisher in sparse/AppxManifest.xml
$dir = Join-Path $PSScriptRoot "cert"
New-Item -ItemType Directory -Force $dir | Out-Null

$cert = Get-ChildItem Cert:\CurrentUser\My | Where-Object Subject -eq $subject | Select-Object -First 1
if (-not $cert) {
  $cert = New-SelfSignedCertificate -Type Custom -Subject $subject -KeyUsage DigitalSignature `
    -FriendlyName "Keby Island (dev signing)" -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddYears(5) `
    -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")
}
$secure = ConvertTo-SecureString $Password -AsPlainText -Force
Export-PfxCertificate -Cert $cert -FilePath (Join-Path $dir "keby-dev.pfx") -Password $secure | Out-Null
Export-Certificate -Cert $cert -FilePath (Join-Path $dir "keby-dev.cer") | Out-Null

Write-Host "Certificate ready in $dir"
Write-Host "Trust it once, in PowerShell as Administrator:"
Write-Host "  Import-Certificate -FilePath `"$dir\keby-dev.cer`" -CertStoreLocation Cert:\LocalMachine\TrustedPeople"
