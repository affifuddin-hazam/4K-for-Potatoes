// The part in C++: the finished picture (grab.h, from our Video Editor). GPL-3.0-or-later.
#include "grab.h"
extern "C" __declspec(dllimport) void scriptWait(DWORD ms);
extern "C" {
/// Only so that ViceHook.dll is among the libraries this one names (a delayed import, never called): VISE gets its own ViceHook ready for such plugins.
const void* shell_names_vicehook() { return reinterpret_cast<const void*>(&scriptWait); }
/// 0: the hooks are in; else `why` says what is missing.
int shell_open(char* why, int cap) {
    std::string w;
    if (grab::open(w)) return 0;
    strncpy_s(why, cap, w.c_str(), _TRUNCATE);
    return 1;
}
void shell_close() { grab::close(); }
int shell_is_stuck() { return grab::g_stuck; }
/// The interface over the picture is kept out, or not.
void shell_hide(int on) { if (on) grab::hide(); else grab::g_hide = false; }
/// So many views of the interface were emptied since it is kept out.
unsigned shell_blanked() { return grab::g_blanked.load(); }
unsigned shell_shown() { return grab::g_presents.load(); }
void shell_ask() { grab::ask(); }
/// 0: not yet, 1: there, 2: it went wrong.
int shell_state() { const int s = grab::g_state.load(std::memory_order_acquire); return s == grab::kThere ? 1 : s == grab::kFailed ? 2 : 0; }
const char* shell_why() { return grab::g_why; }
const char* shell_passed() { const char* p = grab::g_passed.load(); return p ? p : ""; }
void shell_size(unsigned* w, unsigned* h) { *w = grab::g_w, *h = grab::g_h; }
/// Red, green and blue without anything between them.
void shell_read(unsigned char* to) { const auto& p = grab::g_px; for (size_t i = 0, n = p.size() / 4; i < n; ++i) to[3 * i] = p[4 * i], to[3 * i + 1] = p[4 * i + 1], to[3 * i + 2] = p[4 * i + 2]; }
/// Done with it, or not wanted any more.
/// Bytes left of what Windows lets this program have of the card; all bits: not known.
unsigned long long shell_left() {
    IDXGIFactory4* f = nullptr;
    if (FAILED(CreateDXGIFactory1(IID_PPV_ARGS(&f)))) return ~0ull;
    unsigned long long left = ~0ull, most = 0;
    IDXGIAdapter1* a = nullptr;
    for (UINT i = 0; f->EnumAdapters1(i, &a) == S_OK; ++i) {
        IDXGIAdapter3* a3 = nullptr;
        DXGI_QUERY_VIDEO_MEMORY_INFO m{};
        // the card the game is on is the one it uses most of
        if (SUCCEEDED(a->QueryInterface(IID_PPV_ARGS(&a3))) && SUCCEEDED(a3->QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &m)) && m.CurrentUsage > most)
            most = m.CurrentUsage, left = m.Budget > m.CurrentUsage ? m.Budget - m.CurrentUsage : 0;
        grab::drop(a3), grab::drop(a);
    }
    grab::drop(f);
    return left;
}
void shell_forget() { grab::g_state.store(grab::kIdle, std::memory_order_release); }
}
