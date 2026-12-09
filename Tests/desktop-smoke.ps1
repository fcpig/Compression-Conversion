param([string]$Executable = 'src-tauri/target/release/batch-media-tool.exe')

$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $Executable).Path
$null = New-Item -Force -ItemType Directory '.tmp/smoke/混合/子目录'
ffmpeg -hide_banner -loglevel error -y -f lavfi -i color=red:s=32x32 -frames:v 1 -update 1 '.tmp/smoke/混合/子目录/小图.png'
if ($LASTEXITCODE -ne 0) { throw 'Could not create PNG fixture' }
ffmpeg -hide_banner -loglevel error -y -f lavfi -i testsrc2=s=640x360:r=30 -f lavfi -i sine=frequency=440 -t 2 -c:v libx264 -crf 10 -c:a aac '.tmp/smoke/混合/视频.mp4'
if ($LASTEXITCODE -ne 0) { throw 'Could not create MP4 fixture' }

$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9227'
$env:WEBVIEW2_USER_DATA_FOLDER = Join-Path (Get-Location) ".tmp/smoke/webview-$PID"
$process = Start-Process -FilePath $exe -WindowStyle Hidden -PassThru
try {
    $ready = $false
    for ($attempt = 0; $attempt -lt 30; $attempt++) {
        try {
            $response = Invoke-RestMethod http://127.0.0.1:9227/json/list -TimeoutSec 1
            if ($response | Where-Object { $_.url -like '*tauri*' }) { $ready = $true; break }
        } catch {
            Start-Sleep -Milliseconds 300
        }
    }
    if (-not $ready) { throw 'Desktop test window did not start' }
    node Tests/desktop-smoke.mjs
    if ($LASTEXITCODE -ne 0) { throw 'Desktop smoke test failed' }
} finally {
    if (-not $process.HasExited) { Stop-Process -InputObject $process }
    Remove-Item Env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS,Env:WEBVIEW2_USER_DATA_FOLDER
}
