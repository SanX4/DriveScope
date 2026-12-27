; DriveScope's additions to Tauri's installer. Both hooks run before the template's own "app is running" step,
; which would offer to end the app (and does so without asking in a silent run). A user's scan is never terminated.

!define DRIVESCOPE_OLD_ID "7292fbac-2643-50a2-9a33-841e1ed48ed3"   ; the Electron installer (1.6.1 and earlier)

!macro DRIVESCOPE_REFUSE_IF_RUNNING
  nsis_tauri_utils::FindProcessCurrentUser "DriveScope.exe"
  Pop $R0
  ${If} $R0 = 0
    ${IfNot} ${Silent}
      MessageBox MB_ICONINFORMATION|MB_OK "Please close DriveScope yourself, then run setup or uninstall again. Any scan can be stopped safely in the app."
    ${EndIf}
    SetErrorLevel 2
    Quit
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  ; DriveScope starts its own update and closes, so give it up to 30 seconds to be gone.
  ${If} $UpdateMode = 1
    StrCpy $R2 0
    ${Do}
      nsis_tauri_utils::FindProcessCurrentUser "DriveScope.exe"
      Pop $R0
      ${If} $R0 <> 0
        ${ExitDo}
      ${EndIf}
      Sleep 250
      IntOp $R2 $R2 + 1
    ${LoopUntil} $R2 >= 120
  ${EndIf}
  !insertmacro DRIVESCOPE_REFUSE_IF_RUNNING

  ; An earlier Electron version is removed by its own uninstaller first, so two copies never sit side by side.
  ; It keeps the app data (settings, scan history, cleanup log), which this version reads.
  ReadRegStr $R1 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${DRIVESCOPE_OLD_ID}" "QuietUninstallString"
  ${If} $R1 != ""
    MessageBox MB_ICONINFORMATION|MB_OKCANCEL "An earlier DriveScope is installed. Setup will remove it first; your settings and scan history are kept." /SD IDOK IDOK +3
      SetErrorLevel 2
      Quit
    ExecWait '$R1'
    ; The old uninstaller continues in a copy of itself, so wait for its registration to go (up to a minute).
    StrCpy $R2 0
    ${Do}
      ReadRegStr $R1 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${DRIVESCOPE_OLD_ID}" "UninstallString"
      ${If} $R1 == ""
        ${ExitDo}
      ${EndIf}
      Sleep 500
      IntOp $R2 $R2 + 1
    ${LoopUntil} $R2 >= 120
    ${If} $R1 != ""
      ${IfNot} ${Silent}
        MessageBox MB_ICONSTOP|MB_OK "The earlier DriveScope could not be removed. Uninstall it from Windows Settings, then run setup again."
      ${EndIf}
      SetErrorLevel 2
      Quit
    ${EndIf}
    SetOutPath $INSTDIR
  ${EndIf}

  ; Never write into a folder that holds other things and is not an existing DriveScope.
  ${IfNot} ${FileExists} "$INSTDIR\DriveScope.exe"
    ${DirState} "$INSTDIR" $R0
    ${If} $R0 = 1
      ${IfNot} ${Silent}
        MessageBox MB_ICONSTOP|MB_OK "DriveScope cannot use this folder: it already holds other files. Choose an empty folder."
      ${EndIf}
      SetErrorLevel 2
      Quit
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro DRIVESCOPE_REFUSE_IF_RUNNING
!macroend
