@echo off
rem Builds dwtest.exe with the MSVC Build Tools (output in ..\..\build\dwtest).
setlocal
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul || exit /b 1
set OUT=%~dp0..\..\build\dwtest
if not exist "%OUT%" mkdir "%OUT%"
cl /nologo /std:c++20 /EHsc /O2 /W4 /utf-8 /DUNICODE /D_UNICODE "%~dp0main.cpp" /Fo"%OUT%\\" /Fe"%OUT%\dwtest.exe" /link d2d1.lib dwrite.lib d3d11.lib dxgi.lib windowscodecs.lib ole32.lib || exit /b 1
echo built %OUT%\dwtest.exe
