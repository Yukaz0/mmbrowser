# Installs or updates mmbrowser on Windows for the current user, without administrator rights:
#   irm https://raw.githubusercontent.com/Yukaz0/mmbrowser/master/install.ps1 | iex
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    $dest = "$env:LOCALAPPDATA\Programs\mmbrowser"
    if (Get-Process mmbrowser -ErrorAction SilentlyContinue) { throw 'Close mmbrowser first, then run this again.' }

    Write-Host 'Downloading mmbrowser...'
    $zip = "$env:TEMP\mmbrowser.zip"
    Invoke-WebRequest 'https://github.com/Yukaz0/mmbrowser/releases/latest/download/mmbrowser-windows-x64.zip' -OutFile $zip -UseBasicParsing
    # The zip holds one folder, mmbrowser.
    Expand-Archive $zip (Split-Path $dest) -Force
    Remove-Item $zip

    $link = (New-Object -ComObject WScript.Shell).CreateShortcut("$([Environment]::GetFolderPath('Programs'))\mmbrowser.lnk")
    $link.TargetPath = "$dest\mmbrowser.exe"
    $link.WorkingDirectory = $dest
    $link.Save()
    Write-Host 'Done. Open mmbrowser from the Start menu.'
}
