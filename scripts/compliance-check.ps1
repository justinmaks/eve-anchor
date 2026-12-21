<#
.SYNOPSIS
  Compliance deny-list (docs/COMPLIANCE.md, rules R1, R3, R4).

.DESCRIPTION
  Fails if any Rust source under crates/ names an API that could send input to
  another window, hook input, crop a thumbnail, or touch another process.
  This is deliberately dumb text matching: it also catches uses that clippy's
  disallowed-methods cannot see (macros, aliases, allow attributes).
  There is no allow-list. If a new feature needs one of these, it needs a
  COMPLIANCE.md review first, not an exception here.
#>
[CmdletBinding()]
param(
    [string]$Root
)
$ErrorActionPreference = 'Stop'
if (-not $Root) {
    # Resolved here, not in the param default: Windows PowerShell 5.1 leaves
    # $PSScriptRoot empty there.
    $Root = Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) '..'
}

$denied = @(
    'SendInput', 'keybd_event', 'mouse_event',            # R1 synthetic input
    'PostMessage', 'SendMessage', 'SendNotifyMessage',    # R1 messages to other windows
    'PostThreadMessage', 'BroadcastSystemMessage',
    'SetWindowsHookEx',                                   # no input hooks by default
    'RECTSOURCE', 'rcSource',                             # R3 cropped thumbnails
    'ReadProcessMemory', 'WriteProcessMemory',            # R4 client memory
    'CreateRemoteThread', 'VirtualAllocEx',               # R4 injection
    'disallowed_methods'                                  # no silencing the clippy guard
)

$files = Get-ChildItem -Path (Join-Path $Root 'crates') -Recurse -Include *.rs, *.toml -File
$hits = @()
foreach ($f in $files) {
    $lines = Get-Content -LiteralPath $f.FullName
    for ($i = 0; $i -lt $lines.Count; $i++) {
        foreach ($word in $denied) {
            if ($lines[$i] -match [regex]::Escape($word)) {
                $hits += '{0}:{1}: "{2}" -> {3}' -f $f.FullName, ($i + 1), $word, $lines[$i].Trim()
            }
        }
    }
}

# The fake-eve feature makes a test program count as an EVE client. It must
# never reach a published build.
$release = Join-Path $Root '.github/workflows/release.yml'
if (Test-Path $release) {
    $text = Get-Content -LiteralPath $release -Raw
    foreach ($word in 'fake-eve', 'all-features') {
        if ($text -match [regex]::Escape($word)) {
            $hits += '{0}: "{1}" -> release builds must not enable test features' -f $release, $word
        }
    }
}

if ($hits.Count -gt 0) {
    Write-Host 'Compliance check FAILED. Denied APIs found:' -ForegroundColor Red
    $hits | ForEach-Object { Write-Host "  $_" }
    Write-Host 'See docs/COMPLIANCE.md. These rules have no exceptions or feature flags.'
    exit 1
}
Write-Host "Compliance check passed ($($files.Count) files scanned)."
exit 0
