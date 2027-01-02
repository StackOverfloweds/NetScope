; Lets routers and devices of private networks reach NetScope through the Windows firewall.
!macro NSIS_HOOK_POSTINSTALL
  nsExec::ExecToLog 'netsh advfirewall firewall delete rule name="NetScope"'
  Pop $0
  nsExec::ExecToLog 'netsh advfirewall firewall add rule name="NetScope" dir=in action=allow program="$INSTDIR\netscope.exe" protocol=UDP localport=53,2055,37008 remoteip=10.0.0.0/8,172.16.0.0/12,192.168.0.0/16'
  Pop $0
  nsExec::ExecToLog 'netsh advfirewall firewall add rule name="NetScope" dir=in action=allow program="$INSTDIR\netscope.exe" protocol=TCP localport=53 remoteip=10.0.0.0/8,172.16.0.0/12,192.168.0.0/16'
  Pop $0
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::ExecToLog 'netsh advfirewall firewall delete rule name="NetScope"'
  Pop $0
!macroend
