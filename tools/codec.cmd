@echo off
setlocal
if not defined VCToolsInstallDir (
  for /f "usebackq tokens=*" %%v in (`"%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do call "%%v\VC\Auxiliary\Build\vcvars64.bat" >nul
)
if "%1"=="visual" (
  cl /nologo /W4 /O2 /utf-8 /EHsc /MT /std:c++17 tools\make_visual.cpp /Folab\make_visual.obj /Felab\make_visual.exe
  exit /b
)
if "%1"=="test" (
  cl /nologo /W4 /O2 /utf-8 /EHsc /MT /std:c++17 tools\make_music.cpp /Folab\make_music.obj /Felab\make_music.exe mfplat.lib mfreadwrite.lib mfuuid.lib ole32.lib mf.lib
  exit /b
)
set "video="
if defined CARGO_FEATURE_VIDEO set "video=/DFINDER_VIDEO"
cl /nologo /W4 /WX /O2 /utf-8 /EHsc /std:c++17 /MT /c src\visual\image.cpp /Fo"%OUT_DIR%\image.obj" || exit /b 1
cl /nologo %video% /W4 /WX /O2 /utf-8 /EHsc /std:c++17 /MT /c src\music\decode.cpp /Fo"%OUT_DIR%\decode.obj" || exit /b 1
cl /nologo /W4 /WX /O1 /utf-8 /EHsc /std:c++17 /MT /c src\home\draw.cpp /Fo"%OUT_DIR%\draw.obj" || exit /b 1
cl /nologo /W4 /WX /O1 /utf-8 /EHsc /std:c++17 /MT /c src\home\shell.cpp /Fo"%OUT_DIR%\shell.obj" || exit /b 1
rc /nologo /i "%OUT_DIR%" /fo "%OUT_DIR%\app.res" assets\app.rc || exit /b 1
lib /nologo /OUT:"%OUT_DIR%\decode.lib" "%OUT_DIR%\decode.obj" "%OUT_DIR%\image.obj" "%OUT_DIR%\draw.obj" "%OUT_DIR%\shell.obj"

