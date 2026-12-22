; mmbrowser-setup.exe: installs for the current user, without administrator rights.
; Built by scripts/build-windows.sh, which passes VERSION, STAGE and OUT.
Target amd64-unicode
Unicode true
SetCompressor /SOLID lzma
RequestExecutionLevel user
ManifestDPIAware true
!include MUI2.nsh
!include LogicLib.nsh

Name "mmbrowser"
OutFile "${OUT}"
; Fixed, because the automatic update only replaces the copy in this folder.
InstallDir "$LOCALAPPDATA\Programs\mmbrowser"
VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "mmbrowser"
VIAddVersionKey FileDescription "mmbrowser setup"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey LegalCopyright "mmbrowser"

!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\mmbrowser"
!define MUI_ICON "${ASSETS}\app.ico"
!define MUI_UNICON "${ASSETS}\app.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\mmbrowser.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open mmbrowser"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; Windows refuses to open a program for writing while it runs.
!macro WAIT_CLOSED
  ${DoWhile} ${FileExists} "$INSTDIR\mmbrowser.exe"
    ClearErrors
    FileOpen $0 "$INSTDIR\mmbrowser.exe" a
    ${IfNot} ${Errors}
      FileClose $0
      ${ExitDo}
    ${EndIf}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "mmbrowser is open. Close it, then choose Retry." /SD IDCANCEL IDRETRY +2
    Abort "mmbrowser is open; nothing was changed."
  ${Loop}
!macroend

; The browser works without the lists, so a failed download is only reported.
!macro LIST name
  nsExec::ExecToLog '"$SYSDIR\curl.exe" -sSfL --proto =https --connect-timeout 10 --max-time 60 -o "$LOCALAPPDATA\mmbrowser\filters\${name}.new" "https://easylist.to/easylist/${name}.txt"'
  Pop $0
  ${If} $0 == 0
    Delete "$LOCALAPPDATA\mmbrowser\filters\${name}.txt"
    Rename "$LOCALAPPDATA\mmbrowser\filters\${name}.new" "$LOCALAPPDATA\mmbrowser\filters\${name}.txt"
  ${Else}
    Delete "$LOCALAPPDATA\mmbrowser\filters\${name}.new"
    DetailPrint "${name} could not be downloaded. Run this setup again to retry."
  ${EndIf}
!macroend

Section
  !insertmacro WAIT_CLOSED
  SetOutPath "$INSTDIR"
  File "${STAGE}/mmbrowser.exe"
  File "${STAGE}/WebView2Loader.dll"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\mmbrowser.lnk" "$INSTDIR\mmbrowser.exe"
  ; No DisplayVersion: the automatic update would leave it wrong.
  WriteRegStr HKCU "${KEY}" DisplayName "mmbrowser"
  WriteRegStr HKCU "${KEY}" DisplayIcon "$INSTDIR\mmbrowser.exe"
  WriteRegStr HKCU "${KEY}" UninstallString '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${KEY}" QuietUninstallString '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${KEY}" NoModify 1
  WriteRegDWORD HKCU "${KEY}" NoRepair 1
  DetailPrint "Downloading ad block lists..."
  CreateDirectory "$LOCALAPPDATA\mmbrowser\filters"
  !insertmacro LIST easylist
  !insertmacro LIST easyprivacy
SectionEnd

; Tabs, bookmarks and settings stay; only what the setup or the update put here goes.
Section Uninstall
  !insertmacro WAIT_CLOSED
  Delete "$INSTDIR\mmbrowser.exe"
  Delete "$INSTDIR\mmbrowser.exe.old"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\WebView2Loader.dll.old"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\mmbrowser.lnk"
  DeleteRegKey HKCU "${KEY}"
SectionEnd
