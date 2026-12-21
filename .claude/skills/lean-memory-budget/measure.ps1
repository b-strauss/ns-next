# Measures the peak working set of each Lean file built alone, one after
# another, by polling every `lean` process while `lake env lean <file>`
# runs. Run it while no other build runs, after `lake build`, so that the
# files' imports are built.
param(
    [Parameter(Mandatory = $true, ValueFromRemainingArguments = $true)]
    [string[]] $Files
)

$modelDirectory = if (Test-Path 'lakefile.toml') { (Get-Location).Path } else { Join-Path (Get-Location).Path 'formal-model' }
if (-not (Test-Path (Join-Path $modelDirectory 'lakefile.toml'))) {
    throw "run from the repository root or from formal-model/"
}

$results = foreach ($file in $Files) {
    $path = (Resolve-Path $file).Path
    $relative = [System.IO.Path]::GetRelativePath($modelDirectory, $path).Replace('\', '/')
    $output = New-TemporaryFile
    $errors = New-TemporaryFile
    $start = Get-Date
    $process = Start-Process -FilePath lake -ArgumentList 'env', 'lean', $relative `
        -WorkingDirectory $modelDirectory -NoNewWindow -PassThru `
        -RedirectStandardOutput $output -RedirectStandardError $errors
    $peak = 0
    while (-not $process.HasExited) {
        Get-Process -Name lean -ErrorAction SilentlyContinue | ForEach-Object {
            if ($_.WorkingSet64 -gt $peak) { $peak = $_.WorkingSet64 }
        }
        Start-Sleep -Milliseconds 200
    }
    $process.WaitForExit()
    [pscustomobject]@{
        File    = $relative
        PeakMB  = [math]::Round($peak / 1MB)
        Seconds = [math]::Round(((Get-Date) - $start).TotalSeconds)
        Exit    = $process.ExitCode
        Budget  = if ($peak -le 3GB) { 'ok' } else { 'OVER 3 GB' }
    }
    Remove-Item $output, $errors
}
$results | Sort-Object PeakMB -Descending | Format-Table -AutoSize
