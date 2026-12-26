; Dissonance — Windows installer (NSIS 3). Per-user, no admin: like the
; Electron app's installer. Built by packaging/package.sh windows:
;   makensis /DVERSION=x.y.z /DBIN=path\to\dissonance.exe /DOUT=dist\...-setup.exe installer.nsi
; With /DHELPER=path\to\dissonance-ffmpeg.exe and /DLICENSES=<folder of .txt>
; it also installs the video helper next to the app, with its licenses.
;
; - Installs to %LOCALAPPDATA%\Programs\Dissonance, Start Menu shortcut,
;   Add/Remove Programs entry, dissonance:// links, uninstaller.
; - /S installs silently and starts the app (the in-app updater runs it
;   this way after the app quit); a normal run offers to start it.
;   /S /NORUN doesn't start it: the update the app installs as you quit it.
; - Upgrades install over the previous version in place.
; - The finish page offers "Start Dissonance with Windows" (on by default):
;   the same HKCU Run value the app's own setting writes (`autostart.rs`,
;   auto-launch), so either side shows the other's choice. A silent
;   (updater) run leaves that choice as it was.

Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"

!ifndef VERSION
  !error "pass /DVERSION=x.y.z"
!endif
!ifndef BIN
  !error "pass /DBIN=<dissonance.exe>"
!endif
!ifndef OUT
  !define OUT "dissonance-${VERSION}-windows-x86_64-setup.exe"
!endif

Name "Dissonance"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\Dissonance"
InstallDirRegKey HKCU "Software\Dissonance" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
BrandingText "Dissonance ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Dissonance"
VIAddVersionKey "FileDescription" "Dissonance installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "AGPL-3.0-or-later"

!define MUI_ICON "..\..\assets\icon.ico"
!define MUI_UNICON "..\..\assets\icon.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\Dissonance.exe"
!define MUI_FINISHPAGE_RUN_TEXT "$(START_NOW)"
; The finish page's second checkbox (meant for a readme) is the autostart one.
!define MUI_FINISHPAGE_SHOWREADME ""
!define MUI_FINISHPAGE_SHOWREADME_TEXT "$(START_WITH_WINDOWS)"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION StartWithWindows

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "PortugueseBR"

LangString START_NOW ${LANG_ENGLISH} "Start Dissonance"
LangString START_NOW ${LANG_PORTUGUESEBR} "Abrir o Dissonance"
LangString START_WITH_WINDOWS ${LANG_ENGLISH} "Start Dissonance with Windows"
LangString START_WITH_WINDOWS ${LANG_PORTUGUESEBR} "Iniciar o Dissonance com o Windows"

; Ticked on the finish page. The install itself removed the value first, so an unticked box
; turns autostart off.
Function StartWithWindows
  ; The value the app's autostart writes (`autostart.rs`): the exe path, quoted, and a trailing
  ; space for no arguments. Unquoted, a path with a space (C:\Users\Ana Maria\...) is tried
  ; piece by piece, C:\Users\Ana.exe first.
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Dissonance" '"$INSTDIR\Dissonance.exe" '
  ; Clear a "disabled" flag Task Manager may have left from before.
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" "Dissonance"
FunctionEnd

!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Dissonance"
!define APP_ID "br.net.arida.dissonance"

Section "Dissonance" SecMain
  SectionIn RO
  SetOutPath "$INSTDIR"
  ; A running copy keeps its exe locked: ask it to quit first (an updater
  ; run already quit it; the retry covers the hand-off).
  ClearErrors
  File "/oname=Dissonance.exe" "${BIN}"
  IfErrors 0 +4
    Sleep 2000
    ClearErrors
    File "/oname=Dissonance.exe" "${BIN}"
  ; The video helper (a separate program: ffmpeg, LGPL) and its licenses.
  !ifdef HELPER
    File "/oname=dissonance-ffmpeg.exe" "${HELPER}"
    SetOutPath "$INSTDIR\licenses"
    File "${LICENSES}\*.txt"
    SetOutPath "$INSTDIR"
  !else
    ; A build without it doesn't keep the one of an older version.
    Delete "$INSTDIR\dissonance-ffmpeg.exe"
    RMDir /r "$INSTDIR\licenses"
  !endif
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ; A normal run asks again (finish page); a silent (updater) run keeps the choice.
  IfSilent +2
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Dissonance"

  CreateShortcut "$SMPROGRAMS\Dissonance.lnk" "$INSTDIR\Dissonance.exe" "" "$INSTDIR\Dissonance.exe" 0 SW_SHOWNORMAL "" "Dissonance"

  ; dissonance:// links open the app (the app itself hands a link to a
  ; running copy).
  WriteRegStr HKCU "Software\Classes\dissonance" "" "URL:Dissonance Protocol"
  WriteRegStr HKCU "Software\Classes\dissonance" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\dissonance\DefaultIcon" "" "$INSTDIR\Dissonance.exe,0"
  WriteRegStr HKCU "Software\Classes\dissonance\shell\open\command" "" '"$INSTDIR\Dissonance.exe" "%1"'

  WriteRegStr HKCU "Software\Dissonance" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "Dissonance"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "Dissonance"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\Dissonance.exe"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" "$0"

  ; Silent (updater) runs start the app themselves, except with /NORUN: the
  ; update the app installs as it quits, which stays closed.
  IfSilent 0 run_done
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/NORUN" $R1
  IfErrors 0 run_done
    Exec '"$INSTDIR\Dissonance.exe"'
  run_done:
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\Dissonance.exe"
  Delete "$INSTDIR\dissonance-ffmpeg.exe"
  RMDir /r "$INSTDIR\licenses"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Dissonance.lnk"
  DeleteRegKey HKCU "Software\Classes\dissonance"
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\${APP_ID}"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Dissonance"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" "Dissonance"
  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegKey HKCU "Software\Dissonance"
  ; Settings and the session token stay (reinstalls keep you signed in).
SectionEnd
