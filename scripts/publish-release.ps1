# Prepares the installer and the file installed widgets check for updates, then publishes both. -DryRun skips publishing.
param([Parameter(Mandatory)][string]$Tag, [string]$BaseUrl = "https://github.com/abdelrhmanmostafa/claude-monitor/releases/download/$Tag", [switch]$DryRun)
$ErrorActionPreference = 'Stop'
$version = $Tag.TrimStart('v')
$out = New-Item -ItemType Directory -Force "src-tauri/target/release-files"
$built = "src-tauri/target/release/bundle/nsis/Claude Monitor_${version}_x64-setup.exe"

# Both hold a key id in bytes 2-9 of their second line. A mismatch would publish an update no widget accepts.
function Get-KeyId([string]$Encoded) {
  $line = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($Encoded.Trim())).Split("`n")[1]
  [BitConverter]::ToString([Convert]::FromBase64String($line.Trim()), 2, 8)
}
$signature = [IO.File]::ReadAllText((Resolve-Path "$built.sig"))
$pubkey = (Get-Content src-tauri/tauri.windows.conf.json -Raw | ConvertFrom-Json).plugins.updater.pubkey
if ((Get-KeyId $signature) -ne (Get-KeyId $pubkey)) { throw "TAURI_SIGNING_PRIVATE_KEY does not match the public key in tauri.windows.conf.json" }

Copy-Item $built "$out/claude-monitor-setup.exe"
$json = @{
  version   = $version
  platforms = @{ 'windows-x86_64' = @{ signature = $signature; url = "$BaseUrl/claude-monitor-setup.exe" } }
} | ConvertTo-Json -Depth 4
[IO.File]::WriteAllText("$out/latest.json", $json)
if (-not $DryRun) {
  gh release create $Tag "$out/claude-monitor-setup.exe" "$out/latest.json" --title "Claude Monitor $version" --generate-notes
  if ($LASTEXITCODE) { throw "gh release create failed" }
}
