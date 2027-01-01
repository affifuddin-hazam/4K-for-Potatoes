@echo off
rem "build.cmd" = Photo4K.asi, "build.cmd tests" = the test program (out\tests.txt has its path)
call "C:\Program Files (x86)\Microsoft Visual Studio\2019\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul
cd /d "%~dp0"
set CARGO_TARGET_DIR=%~dp0target
if not exist out mkdir out
set RUSTFLAGS=-C target-feature=+crt-static --remap-path-prefix=%USERPROFILE%\.cargo=cargo --remap-path-prefix=%~dp0=photo4k\ -C link-arg=/PDBALTPATH:%%_PDB%%
cl /nologo /std:c++17 /O2 /MT /EHa /c /utf-8 /W3 /DNOMINMAX /DWIN32_LEAN_AND_MEAN /D_WIN32_WINNT=0x0A00 /D_CRT_SECURE_NO_WARNINGS /Ishell\minhook\include shell\shell.cpp /Fo:out\ || exit /b 2
cl /nologo /O2 /MT /c /W0 /Ishell\minhook\include shell\minhook\src\hook.c shell\minhook\src\buffer.c shell\minhook\src\trampoline.c shell\minhook\src\hde\hde64.c /Fo:out\ || exit /b 3
lib /nologo /out:out\shell.lib out\shell.obj out\hook.obj out\buffer.obj out\trampoline.obj out\hde64.obj || exit /b 4
lib /nologo /def:shell\vicehook.def /machine:x64 /out:out\ViceHook.lib || exit /b 7
if "%1"=="tests" ( cargo test --release --offline -j 8 --no-run 2>&1 || exit /b 5 ) else ( cargo build --release --offline -j 8 || exit /b 6
copy /y target\release\photo4k.dll out\Photo4K.asi >nul )
