@echo off
setlocal
call "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" >nul
if not defined WDK set "WDK=C:\Program Files (x86)\Windows Kits\10"
if not defined WDKV set "WDKV=10.0.26100.0"
if not exist out mkdir out
cl /nologo /kernel /GS- /Gy /W4 /WX /O2 /wd4100 /D_AMD64_ /DAMD64 /D_WIN64 /DNTDDI_VERSION=0x0A000010 /DPOOL_NX_OPTIN=1 /I"%WDK%\Include\%WDKV%\km" /I"%WDK%\Include\%WDKV%\shared" /I"%WDK%\Include\%WDKV%\km\crt" /Fo:out\alsore_mon.obj /c alsore_mon.c || exit /b 1
link /nologo /DRIVER /SUBSYSTEM:NATIVE /ENTRY:DriverEntry /NODEFAULTLIB /RELEASE /INTEGRITYCHECK /OPT:REF /OPT:ICF /OUT:out\alsore_mon.sys out\alsore_mon.obj "%WDK%\Lib\%WDKV%\km\x64\ntoskrnl.lib" "%WDK%\Lib\%WDKV%\km\x64\hal.lib" "%WDK%\Lib\%WDKV%\km\x64\wdmsec.lib" "%WDK%\Lib\%WDKV%\km\x64\BufferOverflowFastFailK.lib" || exit /b 1
echo built out\alsore_mon.sys
