; Additions to electron-builder's assisted installer (package.json, build.nsis.include).
; The pages: progress, then the finish page with "Run Dissonance" and "Start Dissonance with
; Windows". The same choice as the native app's installer (desktop-native/packaging/windows).

; Launching at login is the Run value named after the AppUserModelId (main.js), the one that
; Electron's app.setLoginItemSettings writes: the app's tray item and this box are the same switch.
!define DISSONANCE_RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define DISSONANCE_APPROVED_KEY "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
!define DISSONANCE_RUN_NAME "br.net.arida.dissonance"

!macro customHeader
  !ifndef BUILD_UNINSTALLER
    LangString startWithWindows ${LANG_ENGLISH} "Start Dissonance with Windows"
    LangString startWithWindows ${LANG_PORTUGUESEBR} "Iniciar o Dissonance com o Windows"
  !endif
!macroend

; Installed for the current user only, as before (no "for me / for everyone" page, no admin prompt).
!macro customInstallMode
  StrCpy $isForceCurrentInstall "1"
!macroend

!macro customFinishPage
  Function StartApp
    ${if} ${isUpdated}
      StrCpy $1 "--updated"
    ${else}
      StrCpy $1 ""
    ${endif}
    ${StdUtils.ExecShellAsUser} $0 "$launchLink" "open" "$1"
  FunctionEnd

  Function StartWithWindows
    WriteRegStr HKCU "${DISSONANCE_RUN_KEY}" "${DISSONANCE_RUN_NAME}" '"$INSTDIR\${APP_EXECUTABLE_FILENAME}"'
    ; Turned off once in the Task Manager, it would stay off despite the box.
    DeleteRegValue HKCU "${DISSONANCE_APPROVED_KEY}" "${DISSONANCE_RUN_NAME}"
  FunctionEnd

  !define MUI_FINISHPAGE_RUN
  !define MUI_FINISHPAGE_RUN_FUNCTION "StartApp"
  ; The "show readme" box, used for the second option.
  !define MUI_FINISHPAGE_SHOWREADME ""
  !define MUI_FINISHPAGE_SHOWREADME_TEXT "$(startWithWindows)"
  !define MUI_FINISHPAGE_SHOWREADME_FUNCTION StartWithWindows
  !insertmacro MUI_PAGE_FINISH
!macroend

!macro customInstall
  ; Installing by hand asks again (the box decides); a silent install, as the updates are, keeps the choice.
  ${ifNot} ${Silent}
    DeleteRegValue HKCU "${DISSONANCE_RUN_KEY}" "${DISSONANCE_RUN_NAME}"
  ${endIf}
!macroend

!macro customUnInstall
  ; An update runs the old uninstaller too: only a real uninstall removes the entry.
  ${ifNot} ${isUpdated}
    DeleteRegValue HKCU "${DISSONANCE_RUN_KEY}" "${DISSONANCE_RUN_NAME}"
    DeleteRegValue HKCU "${DISSONANCE_APPROVED_KEY}" "${DISSONANCE_RUN_NAME}"
  ${endIf}
!macroend
