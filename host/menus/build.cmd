@call "C:\Program Files (x86)\Microsoft Visual Studio\2019\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul
@cd /d "%~dp0"
@cl /nologo /std:c++17 /O2 /MT /EHa /utf-8 /W3 /DNOMINMAX /DWIN32_LEAN_AND_MEAN /D_WIN32_WINNT=0x0A00 /D_CRT_SECURE_NO_WARNINGS %1 menus.cpp /Fe:menus.exe user32.lib dxgi.lib d3d12.lib && .\menus.exe
