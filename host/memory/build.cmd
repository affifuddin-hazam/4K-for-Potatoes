@call "C:\Program Files (x86)\Microsoft Visual Studio\2019\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul
@cd /d "%~dp0"
@cl /nologo /std:c++17 /O2 /MT /EHa /utf-8 /W3 /DNOMINMAX /DWIN32_LEAN_AND_MEAN /D_WIN32_WINNT=0x0A00 /D_CRT_SECURE_NO_WARNINGS %1 memory.cpp ..\..\out\shell.obj ..\..\out\hook.obj ..\..\out\buffer.obj ..\..\out\trampoline.obj ..\..\out\hde64.obj ..\..\out\ViceHook.lib delayimp.lib /link /DELAYLOAD:ViceHook.dll /OUT:memory.exe user32.lib dxgi.lib d3d12.lib && .\memory.exe
