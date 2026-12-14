<#
.SYNOPSIS
  Moves large model files to another drive and leaves a link behind, so nothing else changes.

.DESCRIPTION
  Each file is copied, the copy is checked against the original (SHA-256), and only then is the
  original deleted and replaced by a file link to the copy. Saraswati, Ollama, llama.cpp,
  stable-diffusion.cpp and ComfyUI keep finding the file at its old path.

  A file that a program has open is left where it is: the delete fails and the script stops,
  with the original untouched and a verified copy on the other drive.

  Creating file links needs an elevated PowerShell (or Windows Developer Mode).

  A model on a slower drive only loads more slowly; once loaded it runs at the same speed.
  Measured on this PC (winsat): C: reads 4,578 MB/s, D: 1,187 MB/s, so a 22 GB model takes
  about 19 s to read from D: instead of about 5 s.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\move-model-files.ps1 -Files 'gguf\Qwen3.6-35B-A3B-UD-Q4_K_M.gguf'

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\move-model-files.ps1 -Back -Files 'gguf\Qwen3.6-35B-A3B-UD-Q4_K_M.gguf'
#>
param(
    # Paths below the models folder (%USERPROFILE%\.saraswati\models), e.g. 'media\vae\x.safetensors'.
    [Parameter(Mandatory)][string[]]$Files,
    [string]$To = 'D:\Saraswati\models',
    # Bring the files back: replace each link with the file it points at.
    [switch]$Back
)
$ErrorActionPreference = 'Stop'
$from = Join-Path $env:USERPROFILE '.saraswati\models'
# Started with -File, PowerShell hands over 'a,b' as one string: split it.
$Files = @($Files | ForEach-Object { $_ -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ })

function Copy-Verified([string]$Source, [string]$Target) {
    New-Item -ItemType Directory -Force (Split-Path $Target) | Out-Null
    # /J: unbuffered copying, meant for very large files. One file, same name.
    robocopy (Split-Path $Source) (Split-Path $Target) (Split-Path $Source -Leaf) /J /R:1 /W:1 /NJH /NJS /NDL /NP /NFL | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "robocopy failed for $Source (exit $LASTEXITCODE)" }
    $a = (Get-FileHash -LiteralPath $Source -Algorithm SHA256).Hash
    $b = (Get-FileHash -LiteralPath $Target -Algorithm SHA256).Hash
    if ($a -ne $b) {
        Remove-Item -LiteralPath $Target -Force
        throw "the copy of $Source does not match its original; the copy was removed and the original kept"
    }
    $a.Substring(0, 12).ToLower()
}

foreach ($rel in $Files) {
    if ($rel -match '\.\.' -or [IO.Path]::IsPathRooted($rel)) { throw "give paths below the models folder, not '$rel'" }
    $here = Join-Path $from $rel
    $there = Join-Path $To $rel
    $item = Get-Item -LiteralPath $here
    $started = Get-Date
    if ($Back) {
        if (-not $item.LinkType) { "not a link, nothing to bring back: $rel"; continue }
        $real = ($item.Target -join '')
        $size = (Get-Item -LiteralPath $real).Length
        $free = (Get-PSDrive ($here.Substring(0, 1))).Free
        if ($free - $size -lt 0.15 * ($free + (Get-PSDrive ($here.Substring(0, 1))).Used)) { throw "bringing back $rel would leave less than 15% of the drive free" }
        $temp = "$here.back"
        New-Item -ItemType Directory -Force $temp | Out-Null
        try {
            $hash = Copy-Verified $real (Join-Path $temp (Split-Path $here -Leaf))
            Remove-Item -LiteralPath $here -Force
            Move-Item -LiteralPath (Join-Path $temp (Split-Path $here -Leaf)) -Destination $here
        } finally { Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue }
        Remove-Item -LiteralPath $real -Force
        "brought back {0}: {1:N2} GB in {2:N0} s, sha256 {3}... equal on both drives" -f $rel, ($size / 1e9), ((Get-Date) - $started).TotalSeconds, $hash
        continue
    }
    if ($item.LinkType) { "already a link: $rel -> $($item.Target)"; continue }
    $drive = Get-PSDrive ($To.Substring(0, 1))
    if ($drive.Free - $item.Length -lt 0.15 * ($drive.Free + $drive.Used)) { throw "moving $rel would leave less than 15% of $($drive.Name): free" }
    $hash = Copy-Verified $here $there
    Remove-Item -LiteralPath $here -Force
    New-Item -ItemType SymbolicLink -Path $here -Target $there | Out-Null
    $link = Get-Item -LiteralPath $here
    "moved {0}: {1:N2} GB in {2:N0} s, sha256 {3}... equal on both drives; link: {4} -> {5}" -f $rel, ($item.Length / 1e9), ((Get-Date) - $started).TotalSeconds, $hash, $link.LinkType, ($link.Target -join '')
}
Get-PSDrive C, ($To.Substring(0, 1)) | ForEach-Object { '{0}: {1:N0} GB free of {2:N0} GB ({3:P0})' -f $_.Name, ($_.Free / 1GB), (($_.Free + $_.Used) / 1GB), ($_.Free / ($_.Free + $_.Used)) }
