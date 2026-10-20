!include nsDialogs.nsh
!include LogicLib.nsh
!include FileFunc.nsh
!include MUI2.nsh

; Never terminate a user's scan or application during installation/uninstallation.
!macro customCheckAppRunning
  nsProcess::_FindProcess "DriveScope.exe"
  Pop $0
  ${If} $0 == 0
    ${IfNot} ${Silent}
      MessageBox MB_ICONINFORMATION|MB_OK "Please close DriveScope yourself, then run setup or uninstall again. Any scan can be stopped safely in the app."
    ${EndIf}
    SetErrorLevel 2
    Quit
  ${EndIf}
!macroend

!macro customWelcomePage
  !insertmacro MUI_PAGE_WELCOME
!macroend

!macro customInstallMode
  StrCpy $isForceCurrentInstall "1"
  StrCpy $isForceMachineInstall "0"
!macroend

!ifndef BUILD_UNINSTALLER
Var DesktopCheck
Var DesktopWanted

Function VerifyInstallDirectory
  InitPluginsDir
  SetOutPath $PLUGINSDIR
  File /oname=install-safety.ps1 "${BUILD_RESOURCES_DIR}\install-safety.ps1"
  File /oname=owned-files.json "${BUILD_RESOURCES_DIR}\owned-files.json"
  nsExec::ExecToStack '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$PLUGINSDIR\install-safety.ps1" -Mode Validate -InstallRoot "$INSTDIR" -Manifest "$PLUGINSDIR\owned-files.json" -RegistryKey "Software\${APP_GUID}"'
  Pop $0
  Pop $1
  ${If} $0 != 0
    ${IfNot} ${Silent}
      MessageBox MB_ICONSTOP|MB_OK "DriveScope cannot safely use this folder.$\r$\n$\r$\n$1"
    ${EndIf}
    SetErrorLevel 2
    Quit
  ${EndIf}
FunctionEnd

Function ShortcutPage
  Call VerifyInstallDirectory
  !insertmacro MUI_HEADER_TEXT "Shortcuts" "Choose how you want to open DriveScope."
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateLabel} 0 0 100% 30u "DriveScope will create a Start menu shortcut. You can also add a desktop shortcut."
  Pop $0
  ${NSD_CreateCheckbox} 0 38u 100% 16u "Create a desktop shortcut"
  Pop $DesktopCheck
  ${If} $DesktopWanted != "0"
    ${NSD_Check} $DesktopCheck
  ${EndIf}
  nsDialogs::Show
FunctionEnd

Function ShortcutPageLeave
  ${NSD_GetState} $DesktopCheck $DesktopWanted
FunctionEnd

!macro customPageAfterChangeDir
  Page custom ShortcutPage ShortcutPageLeave
!macroend

!macro customInit
  StrCpy $DesktopWanted "1"
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/NODESKTOP" $1
  ${IfNot} ${Errors}
    StrCpy $DesktopWanted "0"
  ${EndIf}
  ${If} ${Silent}
    Call VerifyInstallDirectory
  ${EndIf}
!macroend

!macro customInstall
  SetOutPath $INSTDIR
  File /oname=drivescope-owned.json "${BUILD_RESOURCES_DIR}\owned-files.json"
  nsExec::ExecToStack '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$PLUGINSDIR\install-safety.ps1" -Mode Register -InstallRoot "$INSTDIR" -Manifest "$PLUGINSDIR\owned-files.json"'
  Pop $0
  Pop $1
  ${If} $0 != 0
    MessageBox MB_ICONSTOP|MB_OK "DriveScope could not finalize its installed-file manifest.$\r$\n$1"
    SetErrorLevel 2
    Quit
  ${EndIf}
  ${If} $DesktopWanted == "0"
    Delete "$newDesktopLink"
  ${EndIf}
!macroend
!endif

!macro customRemoveFiles
  InitPluginsDir
  SetOutPath $PLUGINSDIR
  File /oname=install-safety.ps1 "${BUILD_RESOURCES_DIR}\install-safety.ps1"
  File /oname=owned-files.json "${BUILD_RESOURCES_DIR}\owned-files.json"
  nsExec::ExecToStack '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$PLUGINSDIR\install-safety.ps1" -Mode Remove -InstallRoot "$INSTDIR" -Manifest "$PLUGINSDIR\owned-files.json" -SourceUninstaller "$EXEPATH"'
  Pop $0
  Pop $1
  DetailPrint "$1"
  ${If} $0 != 0
    MessageBox MB_ICONSTOP|MB_OK "DriveScope preserved the installation because removal could not be verified.$\r$\n$1"
    SetErrorLevel 2
    Abort
  ${EndIf}
  RMDir "$INSTDIR"
!macroend
