Name "Sample App"
OutFile "/tmp/wtest/SampleSetup.exe"
InstallDir "$PROGRAMFILES\Sample App"
RequestExecutionLevel admin
Page directory
Page instfiles
Section
  SetOutPath "$INSTDIR"
  File /oname=sample.exe "/tmp/wtest/test32.exe"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateDirectory "$SMPROGRAMS\Sample App"
  CreateShortcut "$SMPROGRAMS\Sample App\Sample App.lnk" "$INSTDIR\sample.exe"
  CreateShortcut "$SMPROGRAMS\Sample App\Uninstall.lnk" "$INSTDIR\uninstall.exe"
SectionEnd
Section Uninstall
  Delete "$INSTDIR\*.*"
SectionEnd
