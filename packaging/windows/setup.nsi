; One file that installs, updates and removes Skylight Control for the current user.
; It works without Skylight, and takes the place of Armourless, its old name.
; scripts/setup.mjs builds it and passes Version, Program, Helper, Root and Output.
;
; Without a window:  SkylightControlSetup.exe /S [/UPDATE] [/R] [/D=folder]
;   /UPDATE  keeps what the user chose before, such as removed shortcuts
;   /R       opens it afterwards
; Armourless up to 0.1.2 updated itself with these, so they have to stay.

; Another name makes a copy for trying it out, which shares nothing with the real one.
!ifndef App
  !define App "Skylight Control"
  !define Id "SkylightControl"
  !define Old "Armourless"
  !define OldData "com.nithkidd.armourless"
!endif
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall"
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"
!define EXE "skylight-control.exe"
!define HELPEREXE "skylight-control-helper.exe"
!define OLDEXE "armourless.exe"

Unicode true
SetCompressor /SOLID lzma
; No administrator rights needed.
RequestExecutionLevel user
ManifestDPIAware true
ManifestDPIAwareness PerMonitorV2
Name "${App}"
Caption "${App}"
UninstallCaption "Remove ${App}"
BrandingText " "
OutFile "${Output}"
InstallDir "$LOCALAPPDATA\${Id}"
; Where it already is.
InstallDirRegKey HKCU "${UNINSTALL}\${Id}" "UninstallString"
Icon "${Root}\crates\app\assets\app.ico"
UninstallIcon "${Root}\crates\app\assets\app.ico"
SetFont "Segoe UI" 9
XPStyle on
ShowInstDetails nevershow
ShowUninstDetails nevershow
AutoCloseWindow true
VIProductVersion "${Version}.0"
VIAddVersionKey "ProductName" "${App}"
VIAddVersionKey "FileDescription" "${App} Setup"
VIAddVersionKey "FileVersion" "${Version}"
VIAddVersionKey "ProductVersion" "${Version}"
VIAddVersionKey "LegalCopyright" "Skylight Control contributors, GPL-3.0-only"

!include LogicLib.nsh
!include nsDialogs.nsh
!include FileFunc.nsh
!include WinMessages.nsh
!include WinVer.nsh
!include x64.nsh
!include Win\RestartManager.nsh

!define BACK 0x0B0B0D
!define INK 0xF5F5F7
!define SOFT 0xA1A1A6

Var Updating
Var Again
Var Startup
Var Check
Var Big
; The folder of an Armourless that is there, or nothing.
Var OldPlace

; --- Black, like the panel -------------------------------------------------

!macro DARK un
Function ${un}Dark
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 20, *i 1, i 4)'
  SetCtlColors $HWNDPARENT ${INK} ${BACK}
  ; The buttons, then the line and the empty text next to them.
  StrCpy $1 1
  ${Do}
    GetDlgItem $0 $HWNDPARENT $1
    System::Call 'uxtheme::SetWindowTheme(p r0, w "DarkMode_Explorer", p 0)'
    SetCtlColors $0 ${INK} ${BACK}
    IntOp $1 $1 + 1
  ${LoopUntil} $1 > 3
  GetDlgItem $0 $HWNDPARENT 3
  ShowWindow $0 ${SW_HIDE}
  GetDlgItem $0 $HWNDPARENT 1028
  ShowWindow $0 ${SW_HIDE}
  GetDlgItem $0 $HWNDPARENT 1256
  ShowWindow $0 ${SW_HIDE}
  GetDlgItem $0 $HWNDPARENT 1035
  ShowWindow $0 ${SW_HIDE}
  GetDlgItem $0 $HWNDPARENT 65535
  ShowWindow $0 ${SW_HIDE}
  CreateFont $Big "Segoe UI Semibold" 18 600
FunctionEnd

; Between the pages: one line of text and the bar.
Function ${un}Work
  Call ${un}Dark
  FindWindow $2 "#32770" "" $HWNDPARENT
  SetCtlColors $2 ${INK} ${BACK}
  GetDlgItem $0 $2 1006
  SetCtlColors $0 ${INK} ${BACK}
  GetDlgItem $0 $2 1027
  ShowWindow $0 ${SW_HIDE}
  ; The icon.
  GetDlgItem $0 $2 1031
  ShowWindow $0 ${SW_HIDE}
  GetDlgItem $0 $2 1004
  System::Call 'uxtheme::SetWindowTheme(p r0, w "", w "")'
  SendMessage $0 ${PBM_SETBARCOLOR} 0 0xB0C71F
  SendMessage $0 ${PBM_SETBKCOLOR} 0 0x2E2C2C
FunctionEnd

!macroend
!insertmacro DARK ""
!insertmacro DARK "un."

; Closes the program at this place, and no other.
!macro CLOSE file
  ${If} ${FileExists} "${file}"
    !insertmacro RestartManager_ShutdownFile "${file}" $0
  ${EndIf}
!macroend

!macro PAGE title text
  nsDialogs::Create 1018
  Pop $2
  SetCtlColors $2 ${INK} ${BACK}
  ${NSD_CreateLabel} 12u 10u 240u 22u "${title}"
  Pop $0
  SetCtlColors $0 ${INK} ${BACK}
  SendMessage $0 ${WM_SETFONT} $Big 1
  ${NSD_CreateLabel} 12u 36u 240u 40u "${text}"
  Pop $0
  SetCtlColors $0 ${SOFT} ${BACK}
!macroend

; Windows draws the words of a dark tick box black, so they stand beside it. The
; box keeps them for screen readers.
!macro TICK text on click
  ${NSD_CreateCheckbox} 12u 82u 10u 12u "${text}"
  Pop $Check
  System::Call 'uxtheme::SetWindowTheme(p $Check, w "DarkMode_Explorer", p 0)'
  SetCtlColors $Check ${INK} ${BACK}
  ${NSD_SetState} $Check ${on}
  ${NSD_CreateLabel} 25u 83u 225u 12u "${text}"
  Pop $0
  SetCtlColors $0 ${INK} ${BACK}
  ${NSD_OnClick} $0 ${click}
!macroend

; --- Install ----------------------------------------------------------------

Page custom Start StartLeave
Page instfiles "" Work
Page custom Done DoneLeave
UninstPage custom un.Start un.StartLeave
UninstPage instfiles "" un.Work

Function .onInit
  System::Call 'kernel32::CreateMutexW(p 0, i 0, w "Local\${Id}.setup") ?e'
  Pop $0
  ${If} $0 = 183
    MessageBox MB_OK|MB_ICONINFORMATION "The setup is already open." /SD IDOK
    SetErrorLevel 3
    Quit
  ${EndIf}
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastBuild} 19041
    MessageBox MB_OK|MB_ICONSTOP "${App} needs Windows 11, or Windows 10 version 2004 or newer, with 64 bits." /SD IDOK
    SetErrorLevel 4
    Quit
  ${EndIf}
  ${GetParameters} $1
  ClearErrors
  ${GetOptions} $1 "/UPDATE" $0
  ${IfNot} ${Errors}
    StrCpy $Updating 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $1 "/R" $0
  ${IfNot} ${Errors}
    StrCpy $Again 1
  ${EndIf}
  ReadRegStr $OldPlace HKCU "${UNINSTALL}\${Old}" "UninstallString"
  ${If} $OldPlace != ""
    ; Without the quotes around it.
    StrCpy $OldPlace $OldPlace -1 1
    ${GetParent} $OldPlace $OldPlace
    ${IfNot} ${FileExists} "$OldPlace\${OLDEXE}"
      StrCpy $OldPlace ""
    ${EndIf}
  ${EndIf}
  ; On, unless it is there already and was switched off.
  StrCpy $Startup 1
  ${If} ${FileExists} "$INSTDIR\${EXE}"
    ReadRegStr $0 HKCU "${RUN}" "${Id}"
    ${If} $0 == ""
      StrCpy $Startup 0
    ${EndIf}
  ${ElseIf} $OldPlace != ""
    ReadRegStr $0 HKCU "${RUN}" "${Old}"
    ${If} $0 == ""
      StrCpy $Startup 0
    ${EndIf}
  ${EndIf}
FunctionEnd

Function Start
  Call Dark
  !insertmacro PAGE "${App}" "Fan modes, graphics, screen, battery and lights in one small panel.$\r$\nInstalls for you only and needs no administrator rights."
  !insertmacro TICK "Open ${App} when I sign in" $Startup Flip
  GetDlgItem $0 $HWNDPARENT 1
  ${If} ${FileExists} "$INSTDIR\${EXE}"
  ${OrIf} $OldPlace != ""
    SendMessage $0 ${WM_SETTEXT} 0 "STR:Update"
  ${Else}
    SendMessage $0 ${WM_SETTEXT} 0 "STR:Install"
  ${EndIf}
  ${NSD_SetFocus} $0
  nsDialogs::Show
FunctionEnd

Function StartLeave
  ${NSD_GetState} $Check $Startup
FunctionEnd

!macro FLIP
  Pop $0
  ${NSD_GetState} $Check $1
  IntOp $1 $1 ^ 1
  ${NSD_SetState} $Check $1
!macroend
Function Flip
  !insertmacro FLIP
FunctionEnd
Function un.Flip
  !insertmacro FLIP
FunctionEnd

Section
  SetDetailsPrint textonly
  DetailPrint "Installing..."
  SetDetailsPrint none
  SetOutPath $INSTDIR
  SetOverwrite try
  ClearErrors
  ; Next to the old one first, so that a full disk leaves that alone.
  File "/oname=new.part" "${Program}"
  ${If} ${Errors}
    Delete "$INSTDIR\new.part"
    MessageBox MB_OK|MB_ICONSTOP "There is not enough space, or the folder cannot be changed:$\r$\n$INSTDIR" /SD IDOK
    SetErrorLevel 2
    Abort
  ${EndIf}
  !insertmacro CLOSE "$INSTDIR\${EXE}"
  ${If} $OldPlace != ""
    !insertmacro CLOSE "$OldPlace\${OLDEXE}"
  ${EndIf}
  StrCpy $1 0
  ${Do}
    ClearErrors
    Delete "$INSTDIR\${EXE}"
    Rename "$INSTDIR\new.part" "$INSTDIR\${EXE}"
    ${IfNot} ${Errors}
      ${ExitDo}
    ${EndIf}
    Sleep 200
    IntOp $1 $1 + 1
  ${LoopUntil} $1 > 25
  ${If} ${FileExists} "$INSTDIR\new.part"
    Delete "$INSTDIR\new.part"
    MessageBox MB_OK|MB_ICONSTOP "${App} is still open. Quit it from its icon next to the clock, then try again." /SD IDOK
    SetErrorLevel 2
    Abort
  ${EndIf}

  ; Does nothing by itself. The program offers it on laptops that need it.
  File "/oname=${HELPEREXE}" "${Helper}"

  SetOutPath "$INSTDIR\licenses"
  File "/oname=skylight-control.txt" "${Root}\LICENSE"
  File "/oname=glass.txt" "${Root}\crates\glass\LICENSE"
  File "/oname=notices.txt" "${Root}\crates\glass\NOTICE"
  File "/oname=inter-font.txt" "${Root}\crates\glass\assets\ui-font-license.txt"
  SetOutPath $INSTDIR
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; A shortcut the user removed stays away.
  ${If} $Updating <> 1
  ${OrIf} ${FileExists} "$SMPROGRAMS\${Old}.lnk"
    CreateShortcut "$SMPROGRAMS\${App}.lnk" "$INSTDIR\${EXE}"
  ${EndIf}
  ${If} $Startup = 1
    WriteRegStr HKCU "${RUN}" "${Id}" '"$INSTDIR\${EXE}"'
  ${Else}
    DeleteRegValue HKCU "${RUN}" "${Id}"
  ${EndIf}

  WriteRegStr HKCU "${UNINSTALL}\${Id}" "DisplayName" "${App}"
  WriteRegStr HKCU "${UNINSTALL}\${Id}" "DisplayVersion" "${Version}"
  WriteRegStr HKCU "${UNINSTALL}\${Id}" "DisplayIcon" "$INSTDIR\${EXE}"
  WriteRegStr HKCU "${UNINSTALL}\${Id}" "Publisher" "Skylight"
  WriteRegStr HKCU "${UNINSTALL}\${Id}" "URLInfoAbout" "https://github.com/COPPSARY/skylight-control"
  WriteRegStr HKCU "${UNINSTALL}\${Id}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL}\${Id}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL}\${Id}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL}\${Id}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}\${Id}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${UNINSTALL}\${Id}" "EstimatedSize" $0

  ${If} $OldPlace != ""
    ; Its settings stay where they are, and are taken over at the first start.
    Delete "$OldPlace\${OLDEXE}"
    Delete "$OldPlace\uninstall.exe"
    RMDir "$OldPlace"
    Delete "$SMPROGRAMS\${Old}.lnk"
    ${If} ${FileExists} "$DESKTOP\${Old}.lnk"
      CreateShortcut "$DESKTOP\${App}.lnk" "$INSTDIR\${EXE}"
      Delete "$DESKTOP\${Old}.lnk"
    ${EndIf}
    DeleteRegValue HKCU "${RUN}" "${Old}"
    DeleteRegKey HKCU "${UNINSTALL}\${Old}"
    DeleteRegKey HKCU "Software\${Old}\${Old}"
    DeleteRegKey /ifempty HKCU "Software\${Old}"
    ; Only the cache of its browser, up to hundreds of megabytes.
    RMDir /r "$LOCALAPPDATA\${OldData}\EBWebView"
  ${EndIf}
  ClearErrors
  SetAutoClose true
SectionEnd

Function .onInstSuccess
  ${If} ${Silent}
  ${AndIf} $Again = 1
    Exec '"$INSTDIR\${EXE}"'
  ${EndIf}
FunctionEnd

; Nobody should be left without the version that was open.
Function .onInstFailed
  ${If} ${Silent}
  ${AndIf} $Again = 1
    ${If} ${FileExists} "$INSTDIR\${EXE}"
      Exec '"$INSTDIR\${EXE}"'
    ${ElseIf} $OldPlace != ""
      Exec '"$OldPlace\${OLDEXE}"'
    ${EndIf}
  ${EndIf}
FunctionEnd

Function Done
  Call Dark
  !insertmacro PAGE "Ready" "Its icon is next to the clock. Click it to open the panel."
  !insertmacro TICK "Open ${App} now" 1 Flip
  GetDlgItem $0 $HWNDPARENT 1
  SendMessage $0 ${WM_SETTEXT} 0 "STR:Finish"
  ${NSD_SetFocus} $0
  GetDlgItem $0 $HWNDPARENT 2
  ShowWindow $0 ${SW_HIDE}
  nsDialogs::Show
FunctionEnd

Function DoneLeave
  ${NSD_GetState} $Check $0
  ${If} $0 = 1
    Exec '"$INSTDIR\${EXE}"'
  ${EndIf}
FunctionEnd

; --- Remove -----------------------------------------------------------------

Function un.onInit
  StrCpy $Startup 0
  ${un.GetParameters} $1
  ClearErrors
  ${un.GetOptions} $1 "/UPDATE" $0
  ${IfNot} ${Errors}
    StrCpy $Updating 1
  ${EndIf}
FunctionEnd

Function un.Start
  Call un.Dark
  !insertmacro PAGE "Remove ${App}?" "The program, its shortcut and its place in the startup apps go away. What you set on the laptop itself, such as the charge limit, stays as it is."
  !insertmacro TICK "Also remove my settings" 0 un.Flip
  GetDlgItem $0 $HWNDPARENT 1
  SendMessage $0 ${WM_SETTEXT} 0 "STR:Remove"
  nsDialogs::Show
FunctionEnd

Function un.StartLeave
  ; For the uninstaller this is about the settings.
  ${NSD_GetState} $Check $Startup
FunctionEnd

Section Uninstall
  SetDetailsPrint textonly
  DetailPrint "Removing..."
  SetDetailsPrint none
  ${If} $Updating <> 1
    ; Takes itself out of the plugins of Skylight, if it is one.
    ${If} ${FileExists} "$INSTDIR\${EXE}"
      ExecWait '"$INSTDIR\${EXE}" --leave'
    ${EndIf}
    !if "${Id}" == "SkylightControl"
      ; The only part that is not in the user's own folder, so Windows asks before it goes.
      ReadRegStr $0 HKLM "SYSTEM\CurrentControlSet\Services\SkylightControlHelper" "ImagePath"
      ${If} $0 != ""
      ${AndIf} ${FileExists} "$INSTDIR\${HELPEREXE}"
        ExecShellWait "runas" "$INSTDIR\${HELPEREXE}" "--remove" SW_HIDE
      ${EndIf}
    !endif
  ${EndIf}
  !insertmacro CLOSE "$INSTDIR\${EXE}"
  StrCpy $1 0
  ${Do}
    ClearErrors
    Delete "$INSTDIR\${EXE}"
    ${IfNot} ${Errors}
      ${ExitDo}
    ${EndIf}
    Sleep 200
    IntOp $1 $1 + 1
  ${LoopUntil} $1 > 25
  ${If} ${FileExists} "$INSTDIR\${EXE}"
    MessageBox MB_OK|MB_ICONSTOP "${App} is still open. Quit it from its icon next to the clock, then try again." /SD IDOK
    SetErrorLevel 2
    Abort
  ${EndIf}
  Delete "$INSTDIR\${HELPEREXE}"
  Delete "$INSTDIR\licenses\skylight-control.txt"
  Delete "$INSTDIR\licenses\glass.txt"
  Delete "$INSTDIR\licenses\notices.txt"
  Delete "$INSTDIR\licenses\inter-font.txt"
  RMDir "$INSTDIR\licenses"
  Delete "$INSTDIR\uninstall.exe"
  SetOutPath $TEMP
  ; Only if nothing else is in it.
  RMDir "$INSTDIR"
  ${If} $Updating <> 1
    Delete "$SMPROGRAMS\${App}.lnk"
    Delete "$DESKTOP\${App}.lnk"
    DeleteRegValue HKCU "${RUN}" "${Id}"
  ${EndIf}
  DeleteRegKey HKCU "${UNINSTALL}\${Id}"
  ${If} $Startup = 1
    RMDir /r "$APPDATA\${Id}"
    RMDir /r "$LOCALAPPDATA\${Id}\data"
    RMDir "$LOCALAPPDATA\${Id}"
    ; Or a new installation would take these over again.
    RMDir /r "$APPDATA\${Old}"
    RMDir /r "$LOCALAPPDATA\${OldData}"
  ${EndIf}
  ClearErrors
  SetAutoClose true
SectionEnd
