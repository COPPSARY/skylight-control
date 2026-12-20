!define ARMOURLESS_RUN "Software\Microsoft\Windows\CurrentVersion\Run"
Var RegisterStartup

!macro NSIS_HOOK_PREINSTALL
  ; A missing entry on an existing installation means startup was turned off.
  StrCpy $RegisterStartup 1
  ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
  ${OrIf} $UpdateMode = 1
    ReadRegStr $0 HKCU "${ARMOURLESS_RUN}" "${PRODUCTNAME}"
    ${If} $0 == ""
      StrCpy $RegisterStartup 0
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Tauri removes this entry on uninstall.
  ${If} $RegisterStartup = 1
    WriteRegStr HKCU "${ARMOURLESS_RUN}" "${PRODUCTNAME}" '"$INSTDIR\${MAINBINARYNAME}.exe"'
  ${EndIf}
!macroend
