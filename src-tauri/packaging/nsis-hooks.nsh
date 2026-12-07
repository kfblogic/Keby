; Registers the sparse package (package identity for live notifications) for the
; installed app, and removes it on uninstall. If Windows refuses it (certificate
; not trusted yet), the app still installs and runs, just without notifications.

!macro NSIS_HOOK_POSTINSTALL
  SetOutPath $INSTDIR
  ; Tauri copies this file to target\<profile>\nsis\x64\ before compiling, so
  ; climb back to src-tauri\ to reach the package build-sparse.ps1 made.
  File "${__FILEDIR__}\..\..\..\..\packaging\out\keby-sparse.msix"
  ; With an external location Windows reads the logos (taskbar, Task Manager)
  ; from the app folder, not the package: they must sit next to the exe.
  File "${__FILEDIR__}\..\..\..\..\packaging\out\stage\resources.pri"
  SetOutPath $INSTDIR\Assets
  File "${__FILEDIR__}\..\..\..\..\packaging\out\stage\Assets\*.png"
  SetOutPath $INSTDIR
  nsExec::ExecToLog `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -Command "Get-AppxPackage Keby.Island | Remove-AppxPackage; Add-AppxPackage -Path '$INSTDIR\keby-sparse.msix' -ExternalLocation '$INSTDIR'"`
  Pop $0
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::ExecToLog `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -Command "Get-AppxPackage Keby.Island | Remove-AppxPackage"`
  Pop $0
  Delete "$INSTDIR\keby-sparse.msix"
  Delete "$INSTDIR\resources.pri"
  RMDir /r "$INSTDIR\Assets"
!macroend
