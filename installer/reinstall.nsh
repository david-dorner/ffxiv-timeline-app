; Page shown when a previous installation was found: reinstall over it, or
; uninstall first. Passive, silent and update installs skip it and install
; over the previous files.

Var ReinstallPageCheck      ; radio button chosen last time: 1 first, 2 second
Var ReinstallMessage
Var ReinstallFirstOptionText
Var ReinstallSecondOptionText
Var ReinstallDialog
Var ReinstallLabel
Var ReinstallFirstOption
Var ReinstallSecondOption
Var ReinstallSelection
Var ExistingUninstallString
Var ExistingVersionKind     ; "older" or "unknown", used in the message
Var UninstallCommand
Var UninstallExitCode

Function PageReinstall
  ; Nothing to ask without a previous installation
  ReadRegStr $ExistingUninstallString HKCU "${UNINSTKEY}" "UninstallString"
  ${IfThen} $ExistingUninstallString == "" ${|} Abort ${|}

  ${If} $PassiveMode = 1
  ${OrIf} ${Silent}
    Abort
  ${EndIf}

  StrCpy $ExistingVersionKind "older"
  ReadRegStr $ExistingVersion HKCU "${UNINSTKEY}" "DisplayVersion"
  ${IfThen} $ExistingVersion == "" ${|} StrCpy $ExistingVersionKind "unknown" ${|}

  ; ${VersionCompare} gives 1 when the first version is newer, 2 when older
  ${VersionCompare} "${VERSION}" $ExistingVersion $VersionCompareResult
  ${If} $VersionCompareResult = 2
    StrCpy $VersionCompareResult -1
  ${EndIf}

  ${If} $VersionCompareResult = 0
    StrCpy $ReinstallMessage "${PRODUCTNAME} ${VERSION} is already installed. Select the operation you want to perform and click Next to continue."
    StrCpy $ReinstallFirstOptionText "Add/Reinstall components"
    StrCpy $ReinstallSecondOptionText "Uninstall ${PRODUCTNAME}"
    !insertmacro MUI_HEADER_TEXT "Already Installed" "Choose the maintenance option to perform."
  ${ElseIf} $VersionCompareResult = 1
    StrCpy $ReinstallMessage "An $ExistingVersionKind version of ${PRODUCTNAME} is installed on your system. It's recommended that you uninstall the current version before installing. Select the operation you want to perform and click Next to continue."
    StrCpy $ReinstallFirstOptionText "Uninstall before installing"
    StrCpy $ReinstallSecondOptionText "Do not uninstall"
    !insertmacro MUI_HEADER_TEXT "Already Installed" "Choose how you want to install ${PRODUCTNAME}."
  ${Else}
    StrCpy $ReinstallMessage "A newer version of ${PRODUCTNAME} is already installed! It is not recommended that you install an older version. If you really want to install this older version, it's better to uninstall the current version first. Select the operation you want to perform and click Next to continue."
    StrCpy $ReinstallFirstOptionText "Uninstall before installing"
    StrCpy $ReinstallSecondOptionText "Do not uninstall"
    !insertmacro MUI_HEADER_TEXT "Already Installed" "Choose how you want to install ${PRODUCTNAME}."
  ${EndIf}

  nsDialogs::Create 1018
  Pop $ReinstallDialog
  ${IfThen} $(^RTL) = 1 ${|} nsDialogs::SetRTL $(^RTL) ${|}

  ${NSD_CreateLabel} 0 0 100% 24u $ReinstallMessage
  Pop $ReinstallLabel

  ${NSD_CreateRadioButton} 30u 50u -30u 8u $ReinstallFirstOptionText
  Pop $ReinstallFirstOption
  ${NSD_OnClick} $ReinstallFirstOption PageReinstallUpdateSelection

  ${NSD_CreateRadioButton} 30u 70u -30u 8u $ReinstallSecondOptionText
  Pop $ReinstallSecondOption
  ${NSD_OnClick} $ReinstallSecondOption PageReinstallUpdateSelection

  ; The first option is selected the first time and after the second was not chosen
  ${If} $ReinstallPageCheck <> 2
    SendMessage $ReinstallFirstOption ${BM_SETCHECK} ${BST_CHECKED} 0
  ${Else}
    SendMessage $ReinstallSecondOption ${BM_SETCHECK} ${BST_CHECKED} 0
  ${EndIf}

  ${NSD_SetFocus} $ReinstallFirstOption
  nsDialogs::Show
FunctionEnd

Function PageReinstallUpdateSelection
  ${NSD_GetState} $ReinstallFirstOption $ReinstallSelection
  ${If} $ReinstallSelection == ${BST_CHECKED}
    StrCpy $ReinstallPageCheck 1
  ${Else}
    StrCpy $ReinstallPageCheck 2
  ${EndIf}
FunctionEnd

Function PageLeaveReinstall
  ${NSD_GetState} $ReinstallFirstOption $ReinstallSelection

  ; Same version, "Add/Reinstall": install over it. "Uninstall": uninstall
  ; with the uninstaller's own pages (settings stay unless it is asked to
  ; delete them) and leave the installer.
  ${If} $VersionCompareResult = 0
    ${If} $ReinstallSelection = 1
      Return
    ${EndIf}
    Call RunPreviousUninstaller
    Quit
  ${EndIf}

  ; Older or newer version: the first option uninstalls it first (keeping
  ; the settings), the second installs over it.
  ${If} $ReinstallSelection = 1
    StrCpy $UninstallCommand "$ExistingUninstallString /UPDATE"
    Call RunUninstallCommand
  ${EndIf}
FunctionEnd

Function RunPreviousUninstaller
  StrCpy $UninstallCommand "$ExistingUninstallString"
  Call RunUninstallCommand
FunctionEnd

; Runs $UninstallCommand in place (_?=), so that the uninstaller finishes
; before this installer goes on. It cannot delete itself then, hence the
; cleanup afterwards. A cancelled uninstall returns to the page.
Function RunUninstallCommand
  HideWindow
  ClearErrors
  Call GetPreviousInstallLocation
  ExecWait '$UninstallCommand _?=$PreviousInstallDir' $UninstallExitCode
  BringToFront

  ${IfThen} ${Errors} ${|} StrCpy $UninstallExitCode 2 ${|}

  ${If} $UninstallExitCode <> 0
  ${OrIf} ${FileExists} "$PreviousInstallDir\${MAINBINARYNAME}.exe"
    ; Cancelled in the uninstaller
    ${If} $UninstallExitCode = 1
      Abort
    ${EndIf}
    MessageBox MB_ICONEXCLAMATION "Unable to uninstall the previous version. Close ${PRODUCTNAME} and try again."
    Abort
  ${EndIf}

  Delete "$PreviousInstallDir\uninstall.exe"
  RMDir "$PreviousInstallDir"
FunctionEnd
