; Registers the sparse package (package identity for live notifications) for the
; installed native app, and removes it on uninstall. If Windows refuses it (certificate
; not trusted yet), the app still installs and runs, just without live notifications.
;
; cargo-packager copies/includes this hook during NSIS compilation. `KEBY_SPARSE_OUT`
; can be overridden via environment/define; by default we look for `out\` beside this
; script (native\packaging\out) or climb out of a staging subdir if copied.

!ifndef KEBY_SPARSE_OUT
  !define KEBY_SPARSE_OUT "${__FILEDIR__}\out"
!endif

!macro NSIS_HOOK_POSTINSTALL
  SetOutPath $INSTDIR
  File "${KEBY_SPARSE_OUT}\keby-sparse.msix"
  ; With an external location Windows reads the logos (taskbar, Task Manager)
  ; from the app folder, not the package: they must sit next to the exe.
  File "${KEBY_SPARSE_OUT}\stage\resources.pri"
  SetOutPath $INSTDIR\Assets
  File "${KEBY_SPARSE_OUT}\stage\Assets\*.png"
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
