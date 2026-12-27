; The setup program of DriveScope. installer/build.ps1 compiles it and passes VERSION, EXE, OUT and ART.
;
; For one person, without administrator rights. Switches:
;   /S          say and show nothing        /D=<folder>  where to install (last, without quotes)
;   /P          show only the progress      /R           open DriveScope afterwards
;   /NS         make no shortcuts           /UPDATE      wait up to 30 seconds for DriveScope to close, leave shortcuts alone
; Exit codes: 0 installed, 1 cancelled, 2 not possible (DriveScope is open, or the folder cannot be used).
; It never closes DriveScope: a scan may be running.
Unicode true
ManifestDPIAware true
ManifestSupportedOS Win10
RequestExecutionLevel user
SetCompressor /SOLID lzma
SetCompressorDictSize 32

!include MUI2.nsh
!include LogicLib.nsh
!include FileFunc.nsh
!include WinVer.nsh
!include x64.nsh
!include Win\COM.nsh

; What Windows knows DriveScope by. installer/verify-installer.ps1 passes another name, to leave an installed DriveScope alone.
!ifndef ID
  !define ID "DriveScope"
!endif
!define SITE "https://github.com/SanX4/DriveScope"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${ID}"
!define OWN_KEY "Software\DriveScope\${ID}"                                                                  ; written by 1.7.0
!define ELECTRON_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\7292fbac-2643-50a2-9a33-841e1ed48ed3"   ; 1.6.1 and earlier

Name "DriveScope"
OutFile "${OUT}"
; The browse button adds the last part of this to the folder chosen there. The real default is set in .onInit.
InstallDir "C:\not-chosen\${ID}"
BrandingText "DriveScope ${VERSION}"
SetFont "Segoe UI" 9
ShowInstDetails nevershow
ShowUninstDetails nevershow

VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "DriveScope"
VIAddVersionKey CompanyName "DriveScope"
VIAddVersionKey FileDescription "DriveScope Setup"
VIAddVersionKey LegalCopyright "Copyright 2026 The DriveScope authors. Apache License 2.0."
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey ProductVersion "${VERSION}"

Var Before        ; the folder DriveScope is installed in now, or empty
Var BeforeVersion
Var Quietly       ; 1 with /P
Var Reopen        ; 1 with /R
Var Updating      ; 1 with /UPDATE
Var NoShortcuts   ; 1 with /NS
Var Intro
Var Problem

; ---------- the pages ----------
!define MUI_ICON "..\brand\ico\drivescope.ico"
!define MUI_UNICON "..\brand\ico\drivescope.ico"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_RIGHT
!define MUI_HEADERIMAGE_BITMAP "${ART}\header-96.bmp"
!define MUI_WELCOMEFINISHPAGE_BITMAP "${ART}\side-96.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "${ART}\side-96.bmp"
!define MUI_CUSTOMFUNCTION_GUIINIT SharpHeader
!define MUI_CUSTOMFUNCTION_UNGUIINIT un.SharpHeader
!define MUI_ABORTWARNING
!define MUI_ABORTWARNING_TEXT "Stop setting up DriveScope?"
!define MUI_ABORTWARNING_CANCEL_DEFAULT

!define MUI_PAGE_CUSTOMFUNCTION_PRE SharpSide
!define MUI_WELCOMEPAGE_TITLE "See what fills your drives"
!define MUI_WELCOMEPAGE_TEXT "$Intro"
!insertmacro MUI_PAGE_WELCOME

!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfQuiet
!define MUI_PAGE_HEADER_TEXT "Choose where to install"
!define MUI_PAGE_HEADER_SUBTEXT "DriveScope is one small program. It needs no administrator rights."
!define MUI_DIRECTORYPAGE_TEXT_TOP "Setup will install DriveScope in this folder. To use another one, press Browse. Choose an empty folder, or the one DriveScope is already in."
!define MUI_DIRECTORYPAGE_TEXT_DESTINATION "Install DriveScope in"
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE FolderChosen
!insertmacro MUI_PAGE_DIRECTORY

!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfQuiet
!define MUI_PAGE_HEADER_TEXT "Choose the shortcuts"
!define MUI_PAGE_HEADER_SUBTEXT "Point at an item to read what it does."
!define MUI_COMPONENTSPAGE_SMALLDESC
!define MUI_COMPONENTSPAGE_TEXT_TOP "Tick what you want, then press Install."
!define MUI_COMPONENTSPAGE_TEXT_COMPLIST "Setup will add:"
!insertmacro MUI_PAGE_COMPONENTS

!insertmacro MUI_PAGE_INSTFILES

!define MUI_PAGE_CUSTOMFUNCTION_PRE SharpSide
!define MUI_FINISHPAGE_TITLE "DriveScope is ready"
!define MUI_FINISHPAGE_TEXT "Pick a drive, choose Full scan, then press Scan drive.$\r$\n$\r$\nNothing on your PC changes until you select files yourself and confirm. They go to the Recycle Bin, so you can bring them back.$\r$\n$\r$\nDriveScope tells you when there is a new version."
!define MUI_FINISHPAGE_RUN "$INSTDIR\DriveScope.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open DriveScope now"
!define MUI_FINISHPAGE_LINK "Guide and source code on GitHub"
!define MUI_FINISHPAGE_LINK_LOCATION "${SITE}"
!define MUI_FINISHPAGE_LINK_COLOR 2F5FB8
!define MUI_FINISHPAGE_NOREBOOTSUPPORT
!insertmacro MUI_PAGE_FINISH

!define MUI_PAGE_HEADER_TEXT "Remove DriveScope"
!define MUI_PAGE_HEADER_SUBTEXT "The program and its shortcuts will be removed from your PC."
!define MUI_UNCONFIRMPAGE_TEXT_TOP "Your settings, scan history and cleanup log stay in %APPDATA%\DriveScope, for the day you install it again. Delete that folder yourself if you do not want them. Other files in the program's folder stay as well."
!define MUI_UNCONFIRMPAGE_TEXT_LOCATION "Remove from"
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!define MUI_PAGE_CUSTOMFUNCTION_PRE un.SharpSide
!define MUI_FINISHPAGE_TITLE "DriveScope was removed"
!define MUI_FINISHPAGE_TEXT "Your settings and scan history are still in %APPDATA%\DriveScope. You can delete that folder."
!insertmacro MUI_UNPAGE_FINISH

!insertmacro MUI_LANGUAGE "English"

; ---------- pictures drawn for this screen's scaling ----------
!macro PICTURE_FOR_DPI NAME
  System::Call 'user32::GetDC(p0)p.r0'
  System::Call 'gdi32::GetDeviceCaps(pr0,i88)i.r1'
  System::Call 'user32::ReleaseDC(p0,pr0)'
  InitPluginsDir
  ${If} $1 >= 168
    File "/oname=$PLUGINSDIR\modern-${NAME}.bmp" "${ART}\${NAME}-192.bmp"
  ${ElseIf} $1 >= 132
    File "/oname=$PLUGINSDIR\modern-${NAME}.bmp" "${ART}\${NAME}-144.bmp"
  ${ElseIf} $1 >= 108
    File "/oname=$PLUGINSDIR\modern-${NAME}.bmp" "${ART}\${NAME}-120.bmp"
  ${Else}
    File "/oname=$PLUGINSDIR\modern-${NAME}.bmp" "${ART}\${NAME}-96.bmp"
  ${EndIf}
!macroend
!macro PICTURES UN
Function ${UN}SharpHeader
  !insertmacro PICTURE_FOR_DPI header
  !insertmacro MUI_HEADERIMAGE_INITHELPER_LOADIMAGE "" "" 1046 "$PLUGINSDIR\modern-header.bmp"
FunctionEnd
Function ${UN}SharpSide
  !if "${UN}" == ""
    Call SkipIfQuiet
  !endif
  !insertmacro PICTURE_FOR_DPI side
  Rename "$PLUGINSDIR\modern-side.bmp" "$PLUGINSDIR\modern-sharp.bmp"
  CopyFiles /SILENT "$PLUGINSDIR\modern-sharp.bmp" "$PLUGINSDIR\modern-wizard.bmp"
  Delete "$PLUGINSDIR\modern-sharp.bmp"
FunctionEnd
!macroend
!insertmacro PICTURES ""
!insertmacro PICTURES "un."

; ---------- checks ----------
; Fails while the program in FOLDER runs: Windows lets nobody open a running program for writing. Nothing is written.
; ROUNDS is how often to look, a quarter of a second apart. $R0 is 1 when it is still open.
!macro IS_OPEN FOLDER ROUNDS
  StrCpy $R0 0
  ${If} "${FOLDER}" != ""
  ${AndIf} ${FileExists} "${FOLDER}\DriveScope.exe"
    StrCpy $R1 0
    ; Copies that serve an AI assistant have no window to close, so they are asked to end (agent.rs listens).
    System::Call 'kernel32::OpenEvent(i 2, i 0, t "Local\DriveScope.Agents")p.R3'
    ${If} $R3 P<> 0
      System::Call 'kernel32::SetEvent(pR3)'
      System::Call 'kernel32::CloseHandle(pR3)'
    ${EndIf}
    ${Do}
      ClearErrors
      FileOpen $R2 "${FOLDER}\DriveScope.exe" a
      ${IfNot} ${Errors}
        FileClose $R2
        StrCpy $R0 0
        ${ExitDo}
      ${EndIf}
      StrCpy $R0 1
      IntOp $R1 $R1 + 1
      ${If} $R1 >= ${ROUNDS}
        ${ExitDo}
      ${EndIf}
      Sleep 250
    ${Loop}
  ${EndIf}
!macroend
!macro REFUSE_WHILE_OPEN FOLDER ROUNDS
  !define /redef HERE ${__COUNTER__}
  look_${HERE}:
  !insertmacro IS_OPEN "${FOLDER}" ${ROUNDS}
  ${If} $R0 = 1
    MessageBox MB_ICONINFORMATION|MB_RETRYCANCEL "DriveScope is open. Please close it, then press Retry.$\r$\n$\r$\nA scan can be stopped safely in the app." /SD IDCANCEL IDRETRY look_${HERE}
    SetErrorLevel 2
    Quit
  ${EndIf}
!macroend

; Sets $Problem when $INSTDIR cannot be used: it holds other things, or this account may not write there.
Function CheckFolder
  StrCpy $Problem ""
  ${If} ${FileExists} "$INSTDIR\DriveScope.exe"
  ${AndIf} ${FileExists} "$INSTDIR\uninstall.exe"
    Return
  ${EndIf}
  ${DirState} "$INSTDIR" $R0
  ${If} $R0 = 1
    StrCpy $Problem "This folder already holds other files:$\r$\n$INSTDIR$\r$\n$\r$\nPlease choose an empty folder, or a new one."
    Return
  ${EndIf}
  ; The nearest folder that exists is asked for a temporary file, which is deleted at once.
  StrCpy $R1 $INSTDIR
  ${DoUntil} ${FileExists} "$R1\*.*"
    ${GetParent} $R1 $R1
    ${If} $R1 == ""
      ${ExitDo}
    ${EndIf}
  ${Loop}
  ClearErrors
  ${If} $R1 != ""
    GetTempFileName $R2 $R1
    ${IfNot} ${Errors}
      Delete $R2
      ClearErrors
      Return
    ${EndIf}
  ${EndIf}
  ClearErrors
  StrCpy $Problem "DriveScope cannot be installed here:$\r$\n$INSTDIR$\r$\n$\r$\nThe drive is missing, or your account may not write to this folder. Please choose a folder of your own."
FunctionEnd

Function FolderChosen
  Call CheckFolder
  ${If} $Problem != ""
    MessageBox MB_ICONINFORMATION|MB_OK "$Problem"
    Abort
  ${EndIf}
FunctionEnd

Function SkipIfQuiet
  ${If} $Quietly = 1
    Abort
  ${EndIf}
FunctionEnd

; $R0 is 1 when the shortcut LINK opens the program PROGRAM. Others with the same name are left alone.
!macro OPENS LINK PROGRAM
  StrCpy $R0 0
  ${If} ${FileExists} "${LINK}"
    StrCpy $R1 ""
    !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r3 ""
    ${If} $3 P<> 0
      ${IUnknown::QueryInterface} $3 '("${IID_IPersistFile}",.r4)'
      ${If} $4 P<> 0
        ${IPersistFile::Load} $4 '("${LINK}",${STGM_READ})'
        ${IShellLink::GetPath} $3 '(.R1,${NSIS_MAX_STRLEN},n,0)'
        ${IUnknown::Release} $4 ""
      ${EndIf}
      ${IUnknown::Release} $3 ""
    ${EndIf}
    ${If} $R1 == "${PROGRAM}"
      StrCpy $R0 1
    ${EndIf}
  ${EndIf}
!macroend
!macro REMOVE_LINK LINK PROGRAM
  !insertmacro OPENS "${LINK}" "${PROGRAM}"
  ${If} $R0 = 1
    Delete "${LINK}"
  ${EndIf}
!macroend
!macro REMOVE_FILES FOLDER
  Delete "${FOLDER}\DriveScope.exe"
  Delete "${FOLDER}\LICENSE"
  Delete "${FOLDER}\NOTICE"
  Delete "${FOLDER}\THIRD-PARTY-LICENSES.txt"
  Delete "${FOLDER}\README.txt"
  Delete "${FOLDER}\uninstall.exe"
  RMDir "${FOLDER}"
!macroend

; ---------- what is installed ----------
Section "DriveScope" SecApp
  SectionIn RO
  ${If} $Updating = 1
    !insertmacro REFUSE_WHILE_OPEN "$INSTDIR" 120
  ${Else}
    !insertmacro REFUSE_WHILE_OPEN "$INSTDIR" 4
  ${EndIf}
  ${If} $Before != $INSTDIR
    !insertmacro REFUSE_WHILE_OPEN "$Before" 4
  ${EndIf}
  Call CheckFolder
  ${If} $Problem != ""
    MessageBox MB_ICONSTOP|MB_OK "$Problem" /SD IDOK
    SetErrorLevel 2
    Quit
  ${EndIf}
  Call RemoveElectron

  DetailPrint "Installing DriveScope ${VERSION}"
  SetOutPath $INSTDIR
  SetOverwrite try
  ClearErrors
  File "/oname=DriveScope.exe" "${EXE}"
  File "..\LICENSE"
  File "..\NOTICE"
  File "..\THIRD-PARTY-LICENSES.txt"
  File "README.txt"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  ${If} ${Errors}
    MessageBox MB_ICONSTOP|MB_OK "Windows did not let setup write all files to$\r$\n$INSTDIR$\r$\n$\r$\nCheck the free space and your security program, then run setup again." /SD IDOK
    SetErrorLevel 2
    Quit
  ${EndIf}

  WriteRegStr HKCU "${KEY}" "DisplayName" "${ID}"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$\"$INSTDIR\DriveScope.exe$\""
  WriteRegStr HKCU "${KEY}" "Publisher" "DriveScope"
  WriteRegStr HKCU "${KEY}" "Comments" "Shows what is filling your drives"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$\"$INSTDIR$\""
  WriteRegStr HKCU "${KEY}" "UninstallString" "$\"$INSTDIR\uninstall.exe$\""
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" "$\"$INSTDIR\uninstall.exe$\" /S"
  WriteRegStr HKCU "${KEY}" "URLInfoAbout" "${SITE}"
  WriteRegStr HKCU "${KEY}" "URLUpdateInfo" "${SITE}/releases/latest"
  WriteRegStr HKCU "${KEY}" "HelpLink" "${SITE}/issues"
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
  SectionGetSize ${SecApp} $0
  WriteRegDWORD HKCU "${KEY}" "EstimatedSize" $0
  DeleteRegValue HKCU "${KEY}" "MainBinaryName"
  DeleteRegKey HKCU "${OWN_KEY}"
  DeleteRegKey /ifempty HKCU "Software\DriveScope"

  ; Moved to another folder: the program leaves the old one, and so do shortcuts to it.
  ${If} $Before != ""
  ${AndIf} $Before != $INSTDIR
    !insertmacro REMOVE_LINK "$SMPROGRAMS\${ID}.lnk" "$Before\DriveScope.exe"
    !insertmacro REMOVE_LINK "$DESKTOP\${ID}.lnk" "$Before\DriveScope.exe"
    !insertmacro REMOVE_FILES "$Before"
  ${EndIf}
SectionEnd

Section "Start menu shortcut" SecStart
  ${If} $Updating = 0
    Delete "$SMPROGRAMS\${ID}.lnk"
    CreateShortCut "$SMPROGRAMS\${ID}.lnk" "$INSTDIR\DriveScope.exe" "" "" "" "" "" "See what fills your drives"
  ${EndIf}
SectionEnd

Section "Desktop shortcut" SecDesktop
  ${If} $Updating = 0
    Delete "$DESKTOP\${ID}.lnk"
    CreateShortCut "$DESKTOP\${ID}.lnk" "$INSTDIR\DriveScope.exe" "" "" "" "" "" "See what fills your drives"
  ${EndIf}
SectionEnd

Section "-After"
  ${If} $Updating = 0
    ${IfNot} ${SectionIsSelected} ${SecStart}
      !insertmacro REMOVE_LINK "$SMPROGRAMS\${ID}.lnk" "$INSTDIR\DriveScope.exe"
    ${EndIf}
    ${IfNot} ${SectionIsSelected} ${SecDesktop}
      !insertmacro REMOVE_LINK "$DESKTOP\${ID}.lnk" "$INSTDIR\DriveScope.exe"
    ${EndIf}
  ${EndIf}
  ${If} $Reopen = 1
    Exec '"$INSTDIR\DriveScope.exe"'
  ${EndIf}
  ${If} $Quietly = 1
    SetAutoClose true
  ${EndIf}
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecApp} "The program itself, with its licence and a short guide. Always installed."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecStart} "Lets you find DriveScope in the Start menu and with Windows search."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "Puts the DriveScope icon on your desktop."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; Versions up to 1.6.1 have another identity. Their own uninstaller removes them, and keeps the app data.
Function RemoveElectron
  ReadRegStr $R5 HKCU "${ELECTRON_KEY}" "QuietUninstallString"
  ${If} $R5 == ""
    Return
  ${EndIf}
  ; "<folder>\Uninstall DriveScope.exe" /currentuser /S
  StrCpy $R6 ""
  ReadRegStr $R7 HKCU "${ELECTRON_KEY}" "DisplayIcon"
  ${If} $R7 != ""
    ${GetParent} $R7 $R6
  ${EndIf}
  !insertmacro REFUSE_WHILE_OPEN "$R6" 4
  MessageBox MB_ICONINFORMATION|MB_OKCANCEL "An earlier DriveScope is installed. Setup will remove it first. Your settings and scan history are kept." /SD IDOK IDOK remove
    SetErrorLevel 2
    Quit
  remove:
  DetailPrint "Removing the earlier version"
  ExecWait '$R5'
  ; It goes on in a copy of itself, so wait for its registration to go (up to a minute).
  StrCpy $R2 0
  ${Do}
    ReadRegStr $R5 HKCU "${ELECTRON_KEY}" "UninstallString"
    ${If} $R5 == ""
      Return
    ${EndIf}
    Sleep 500
    IntOp $R2 $R2 + 1
  ${LoopUntil} $R2 >= 120
  MessageBox MB_ICONSTOP|MB_OK "The earlier DriveScope could not be removed. Uninstall it in Windows Settings, then run setup again." /SD IDOK
  SetErrorLevel 2
  Quit
FunctionEnd

!macro SWITCH NAME VARIABLE
  StrCpy ${VARIABLE} 0
  ClearErrors
  ${GetOptions} $R9 "${NAME}" $R8
  ${IfNot} ${Errors}
    StrCpy ${VARIABLE} 1
  ${EndIf}
!macroend

Function .onInit
  SetShellVarContext current
  ${IfNot} ${AtLeastWin10}
  ${OrIfNot} ${RunningX64}
    MessageBox MB_ICONSTOP|MB_OK "DriveScope needs 64-bit Windows 10 or Windows 11." /SD IDOK
    SetErrorLevel 2
    Quit
  ${EndIf}
  ${GetParameters} $R9
  !insertmacro SWITCH "/P" $Quietly
  !insertmacro SWITCH "/R" $Reopen
  !insertmacro SWITCH "/UPDATE" $Updating
  !insertmacro SWITCH "/NS" $NoShortcuts

  ; Where DriveScope is now.
  StrCpy $Before ""
  ReadRegStr $R0 HKCU "${KEY}" "UninstallString"
  ${If} $R0 != ""
    StrCpy $R1 $R0 1
    ${If} $R1 == '"'
      StrCpy $R0 $R0 -1 1
    ${EndIf}
    ${GetParent} $R0 $Before
    ReadRegStr $BeforeVersion HKCU "${KEY}" "DisplayVersion"
    ${IfNot} ${FileExists} "$Before\DriveScope.exe"
      StrCpy $Before ""
    ${EndIf}
  ${EndIf}
  ${If} $INSTDIR == "C:\not-chosen\${ID}"
    ${If} $Before != ""
      StrCpy $INSTDIR $Before
    ${Else}
      StrCpy $INSTDIR "$LOCALAPPDATA\${ID}"
    ${EndIf}
  ${EndIf}

  ; An installed DriveScope keeps the shortcuts it has.
  ${If} $NoShortcuts = 1
    !insertmacro UnselectSection ${SecStart}
    !insertmacro UnselectSection ${SecDesktop}
  ${ElseIf} $Before != ""
    !insertmacro OPENS "$SMPROGRAMS\${ID}.lnk" "$Before\DriveScope.exe"
    ${If} $R0 = 0
      !insertmacro UnselectSection ${SecStart}
    ${EndIf}
    !insertmacro OPENS "$DESKTOP\${ID}.lnk" "$Before\DriveScope.exe"
    ${If} $R0 = 0
      !insertmacro UnselectSection ${SecDesktop}
    ${EndIf}
  ${EndIf}

  StrCpy $Intro "DriveScope scans a drive and shows what takes the space: a map of your folders, the largest files, and what changed since last time.$\r$\n$\r$\nIt reads names and sizes, never what is inside a file, and nothing about your files leaves this PC.$\r$\n$\r$\n"
  ${If} $Before == ""
    StrCpy $Intro "$IntroThis will install version ${VERSION}. Press Next to choose the folder."
  ${ElseIf} $BeforeVersion == "${VERSION}"
    StrCpy $Intro "$IntroVersion ${VERSION} is already installed. Setup will install it again. Your settings and scan history stay."
  ${Else}
    StrCpy $Intro "$IntroThis will replace version $BeforeVersion with ${VERSION}. Your settings and scan history stay."
  ${EndIf}
FunctionEnd

; ---------- removing it ----------
Section "Uninstall"
  SetShellVarContext current
  !insertmacro REFUSE_WHILE_OPEN "$INSTDIR" 4
  !insertmacro REMOVE_LINK "$SMPROGRAMS\${ID}.lnk" "$INSTDIR\DriveScope.exe"
  !insertmacro REMOVE_LINK "$DESKTOP\${ID}.lnk" "$INSTDIR\DriveScope.exe"
  SetOutPath $TEMP
  !insertmacro REMOVE_FILES "$INSTDIR"
  ; Only this copy's own registration.
  ReadRegStr $R0 HKCU "${KEY}" "InstallLocation"
  ${If} $R0 == "$\"$INSTDIR$\""
    DeleteRegKey HKCU "${KEY}"
  ${EndIf}
SectionEnd
