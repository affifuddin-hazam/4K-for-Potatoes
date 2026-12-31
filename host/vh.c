// Stands in for ViceHook: names the game's program, mapped but not run (PHOTO4K_GAME: its full path).
#include <windows.h>
static HMODULE g;
__declspec(dllexport) void* getGameBase(void) { if (!g) { wchar_t at[MAX_PATH] = L""; GetEnvironmentVariableW(L"PHOTO4K_GAME", at, MAX_PATH); g = LoadLibraryExW(at, 0, DONT_RESOLVE_DLL_REFERENCES); } return g; }
__declspec(dllexport) void showNotification(const char* t) { OutputDebugStringA(t); }
static void (*g_main)(void);
static DWORD WINAPI run(void* p) { Sleep(1000); g_main(); return 0; }
__declspec(dllexport) void scriptWait(DWORD ms) { Sleep(ms); }
__declspec(dllexport) void scriptRegister(HMODULE m, void (*f)(void)) { g_main = f; CreateThread(0, 0, run, 0, 0, 0); }
