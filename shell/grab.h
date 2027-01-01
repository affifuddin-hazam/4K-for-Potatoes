// Photo 4K (from our Video Editor): the game's finished picture, and its interface kept out of it. GPL-3.0.
// The way in (the swap chain's Present, found on one of our own, and its queue at the same place in the game's) and the
// blanking of VODKA's interface plane follow ViceEditor's capture.cpp and hudhide.cpp: MIT License, Copyright (c) 2026
// crxhvrd. Unlike there, the hooks go in only while a recording is edited, are taken out again, and the views VODKA draws its
// interface through are found in its memory, so that the plugin may be loaded at any time.
#pragma once
#include <atomic>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <mutex>
#include <string>
#include <vector>

#include <windows.h>
#include <d3d12.h>
#include <dxgi1_4.h>

namespace grab {
enum { kIdle, kWanted, kThere, kFailed };
inline std::atomic<int> g_state{kIdle}, g_inside{0};
inline std::atomic<uint32_t> g_presents{0}, g_blanked{0};
inline std::atomic<uint32_t> g_games{0};  // the game's own pictures since hiding began
inline std::atomic<bool> g_hide{false};
inline const char* g_why = "";
inline uintptr_t g_fault = 0;
inline std::vector<uint8_t> g_px;  // RGBA, 8 bits, written before the state says so
inline uint32_t g_w = 0, g_h = 0, g_format = 0;
inline bool g_in = false;
inline int g_heaps = 0;

using PresentFn = HRESULT(STDMETHODCALLTYPE*)(IDXGISwapChain*, UINT, UINT);
using Present1Fn = HRESULT(STDMETHODCALLTYPE*)(IDXGISwapChain1*, UINT, UINT, const DXGI_PRESENT_PARAMETERS*);
using ViewFn = void(STDMETHODCALLTYPE*)(ID3D12Device*, ID3D12Resource*, const D3D12_SHADER_RESOURCE_VIEW_DESC*, D3D12_CPU_DESCRIPTOR_HANDLE);
using StartFn = D3D12_CPU_DESCRIPTOR_HANDLE*(STDMETHODCALLTYPE*)(ID3D12DescriptorHeap*, D3D12_CPU_DESCRIPTOR_HANDLE*);
using WriteFn = void(STDMETHODCALLTYPE*)(ID3D12Device*, ID3D12Resource*, ID3D12Resource*, const D3D12_UNORDERED_ACCESS_VIEW_DESC*, D3D12_CPU_DESCRIPTOR_HANDLE);
struct Hook { void** at = nullptr; void* was = nullptr; void* ours = nullptr; };
enum { hPresent, hPresent1, hView, hWritable, hStart, hMany };
inline Hook g_hooks[hMany];
inline bool g_stuck = false;  // a hook could not be taken out: they all stay, and do nothing while nothing is hidden
inline std::atomic<bool> g_paused{false};  // the game's own menu is open: it has to be seen
inline bool hiding() { return g_hide.load(std::memory_order_relaxed) && !g_paused.load(std::memory_order_relaxed); }
inline void *g_chainVt = nullptr, *g_queueVt = nullptr;
inline size_t g_queueAt = 0;
struct Range { SIZE_T from, to; };
inline Range g_views[8];
inline std::atomic<bool> g_writable[8];  // a heap with views for writing too: a pass over the scene, not the interface
// Tequila: one heap of 32 views (since 1.1.0 of 48), two for each picture shown (the scene, the interface over it). It asks the heap where it
// begins right before it writes the two: that is how it is found. (Not by the command lists that draw with it: in the Direct3D
// that comes with the launchers each open list has a table of functions of its own, seen 2026-12-27.)
inline bool g_tequila = false, g_asTequila = false;  // the second for the tests
inline SIZE_T g_step = 0;
inline std::atomic<SIZE_T> g_sheetAt{0}, g_sheetEnd{0};  // (the end is there before the beginning is)
struct Sheet {
    std::atomic<SIZE_T> at{0}; std::atomic<uint32_t> views{0}, pairs{0}; std::atomic<bool> writable{false};
    bool has(SIZE_T p) const { const SIZE_T from = at.load(); return from && p >= from && p < from + views.load() * g_step; }
};
inline Sheet g_sheets[32];  // heaps of those sizes met so far
inline std::atomic<uint32_t> g_wrote[8];  // how often each heap was written to since the hooks went in
inline std::atomic<const char*> g_passed{nullptr};  // why a swap chain was passed over last: other programs' panels have some too

template <class T> void drop(T*& p) { if (p) p->Release(); p = nullptr; }
inline double clock_() { LARGE_INTEGER f, c; QueryPerformanceFrequency(&f), QueryPerformanceCounter(&c); return static_cast<double>(c.QuadPart) / static_cast<double>(f.QuadPart); }
inline bool peek(const void* at, void** out) { __try { *out = *static_cast<void* const*>(at); return true; } __except (EXCEPTION_EXECUTE_HANDLER) { return false; } }

/// One row of the back buffer as RGBA of 8 bits.
inline bool row(DXGI_FORMAT f, const uint8_t* s, uint8_t* d, uint32_t w) {
    switch (f) {
    case DXGI_FORMAT_R8G8B8A8_UNORM: case DXGI_FORMAT_R8G8B8A8_UNORM_SRGB: std::memcpy(d, s, w * 4ull); return true;
    case DXGI_FORMAT_B8G8R8A8_UNORM: case DXGI_FORMAT_B8G8R8A8_UNORM_SRGB: case DXGI_FORMAT_B8G8R8X8_UNORM:
        for (uint32_t x = 0; x < w; ++x) d[x * 4] = s[x * 4 + 2], d[x * 4 + 1] = s[x * 4 + 1], d[x * 4 + 2] = s[x * 4], d[x * 4 + 3] = 255;
        return true;
    case DXGI_FORMAT_R10G10B10A2_UNORM:
        for (uint32_t x = 0; x < w; ++x) { uint32_t v; std::memcpy(&v, s + x * 4, 4); d[x * 4] = static_cast<uint8_t>((v & 0x3FF) >> 2), d[x * 4 + 1] = static_cast<uint8_t>((v >> 10 & 0x3FF) >> 2), d[x * 4 + 2] = static_cast<uint8_t>((v >> 20 & 0x3FF) >> 2), d[x * 4 + 3] = 255; }
        return true;
    default: return false;  // a picture for a HDR screen among them
    }
}

/// A copy on its way, with all the graphics card uses for it.
struct Copy {
    ID3D12Device* dev = nullptr; ID3D12CommandAllocator* alloc = nullptr; ID3D12GraphicsCommandList* list = nullptr; ID3D12Fence* fence = nullptr; ID3D12Resource* buf = nullptr;
    UINT64 size = 0, value = 0;
    D3D12_PLACED_SUBRESOURCE_FOOTPRINT fp{}; D3D12_RESOURCE_DESC desc{};
    double at = 0;  // when it was handed over; 0: none under way
    void clear() { drop(buf), drop(list), drop(alloc), drop(fence), drop(dev), size = value = 0, at = 0; }
};
inline Copy g_copy;
inline HANDLE g_event = nullptr;
inline std::mutex g_one;

inline void failed(const char* why) { g_why = why, g_state.store(kFailed, std::memory_order_release); }
/// The queue the game's swap chain shows its pictures on.
inline ID3D12CommandQueue* queueOf(IDXGISwapChain* sc) {
    void *vt = nullptr, *q = nullptr, *qvt = nullptr;
    if (!g_queueAt || !peek(sc, &vt) || vt != g_chainVt || !peek(reinterpret_cast<uint8_t*>(sc) + g_queueAt, &q) || !q || !peek(q, &qvt) || qvt != g_queueVt) return nullptr;
    return static_cast<ID3D12CommandQueue*>(q);
}
inline void handOver(IDXGISwapChain* sc) {
    IDXGISwapChain3* s3 = nullptr; ID3D12Resource* bb = nullptr; ID3D12Device* dev = nullptr;
    const auto stop = [&](const char* why) { drop(bb), drop(dev), failed(why); };
    const auto notTheGames = [&](const char* why) { drop(bb), drop(dev), g_passed = why; };  // still wanted: the game's comes too
    if (FAILED(sc->QueryInterface(IID_PPV_ARGS(&s3)))) return notTheGames("a swap chain of an older kind");
    const HRESULT hr = s3->GetBuffer(s3->GetCurrentBackBufferIndex(), IID_PPV_ARGS(&bb));
    drop(s3);
    if (FAILED(hr) || !bb || FAILED(bb->GetDevice(IID_PPV_ARGS(&dev)))) return notTheGames("a picture that is not Direct3D 12's");
    ID3D12CommandQueue* const queue = queueOf(sc);
    if (!queue) return notTheGames("a swap chain whose queue is not known");
    Copy& c = g_copy;
    if (c.dev != dev) {
        c.clear(), c.dev = dev, dev->AddRef();
        if (FAILED(dev->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT, IID_PPV_ARGS(&c.alloc))) || FAILED(dev->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, c.alloc, nullptr, IID_PPV_ARGS(&c.list))) || FAILED(dev->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(&c.fence)))) { c.clear(); return stop("nothing to copy with"); }
        c.list->Close();
    }
    c.desc = bb->GetDesc();
    UINT64 total = 0;
    dev->GetCopyableFootprints(&c.desc, 0, 1, 0, &c.fp, nullptr, nullptr, &total);
    if (!c.buf || c.size < total) {
        drop(c.buf);
        D3D12_HEAP_PROPERTIES heap{}; heap.Type = D3D12_HEAP_TYPE_READBACK;
        D3D12_RESOURCE_DESC d{}; d.Dimension = D3D12_RESOURCE_DIMENSION_BUFFER, d.Width = total, d.Height = 1, d.DepthOrArraySize = 1, d.MipLevels = 1, d.SampleDesc.Count = 1, d.Layout = D3D12_TEXTURE_LAYOUT_ROW_MAJOR;
        if (FAILED(dev->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &d, D3D12_RESOURCE_STATE_COPY_DEST, nullptr, IID_PPV_ARGS(&c.buf)))) return stop("no memory for the copy");
        c.size = total;
    }
    if (FAILED(c.alloc->Reset()) || FAILED(c.list->Reset(c.alloc, nullptr))) return stop("the copy could not be begun");
    D3D12_RESOURCE_BARRIER b{};
    b.Type = D3D12_RESOURCE_BARRIER_TYPE_TRANSITION, b.Transition = {bb, D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES, D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_COPY_SOURCE};
    c.list->ResourceBarrier(1, &b);
    D3D12_TEXTURE_COPY_LOCATION to{}, from{};
    to.pResource = c.buf, to.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT, to.PlacedFootprint = c.fp;
    from.pResource = bb, from.Type = D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX, from.SubresourceIndex = 0;
    c.list->CopyTextureRegion(&to, 0, 0, 0, &from, nullptr);
    std::swap(b.Transition.StateBefore, b.Transition.StateAfter);
    c.list->ResourceBarrier(1, &b);
    if (FAILED(c.list->Close())) return stop("the copy could not be written down");
    ID3D12CommandList* lists[] = {c.list};
    queue->ExecuteCommandLists(1, lists);
    if (FAILED(queue->Signal(c.fence, ++c.value))) return stop("the graphics card was lost");
    c.at = clock_();
    drop(bb), drop(dev);
}
inline bool arrived() { return !g_copy.fence || g_copy.fence->GetCompletedValue() >= g_copy.value; }
inline void unpack() {
    Copy& c = g_copy;
    c.at = 0;
    if (c.fence->GetCompletedValue() == UINT64_MAX) return failed("the graphics card was lost");
    uint8_t* p = nullptr;
    const D3D12_RANGE all{0, static_cast<SIZE_T>(c.size)}, none{0, 0};
    if (FAILED(c.buf->Map(0, &all, reinterpret_cast<void**>(&p))) || !p) return failed("the copy could not be read");
    g_w = static_cast<uint32_t>(c.desc.Width), g_h = c.desc.Height, g_format = c.desc.Format;
    g_px.resize(static_cast<size_t>(g_w) * g_h * 4);
    bool ok = true;
    for (uint32_t y = 0; y < g_h && ok; ++y) ok = row(c.desc.Format, p + c.fp.Offset + static_cast<size_t>(y) * c.fp.Footprint.RowPitch, &g_px[static_cast<size_t>(y) * g_w * 4], g_w);
    c.buf->Unmap(0, &none);
    if (!ok) return failed("the picture is of a kind not known here (HDR?)");
    g_state.store(kThere, std::memory_order_release);
}
/// Each picture shown while one is wanted. The copy takes a few milliseconds; if longer, the game goes on and it is asked again.
inline void take(IDXGISwapChain* sc) {
    Copy& c = g_copy;
    if (c.at > 0 && !arrived()) { if (clock_() - c.at > 4) failed("the graphics card does not finish the copy"); return; }
    if (c.at > 0) return unpack();
    DXGI_SWAP_CHAIN_DESC d{};
    if (FAILED(sc->GetDesc(&d)) || d.BufferDesc.Width < 320) return;  // not the game's
    if (!d.OutputWindow || (GetWindowLongPtrW(d.OutputWindow, GWL_EXSTYLE) & (WS_EX_LAYERED | WS_EX_TRANSPARENT))) { g_passed = "a panel's window"; return; }
    handOver(sc);
    if (g_state.load() != kWanted || c.at <= 0) return;  // went wrong, or was not the game's
    if (!arrived()) {
        if (!g_event) g_event = CreateEventW(nullptr, FALSE, FALSE, nullptr);
        ResetEvent(g_event), c.fence->SetEventOnCompletion(c.value, g_event), WaitForSingleObject(g_event, 100);
    }
    if (arrived()) unpack();
}
inline void takeGuarded(IDXGISwapChain* sc) { __try { take(sc); } __except (g_fault = reinterpret_cast<uintptr_t>(GetExceptionInformation()->ExceptionRecord->ExceptionAddress), EXCEPTION_EXECUTE_HANDLER) { failed("a fault while the picture was copied"); } }
inline void shown(IDXGISwapChain* sc, UINT flags) {
    if (flags & DXGI_PRESENT_TEST) return;
    ++g_presents;
    if (hiding() && queueOf(sc)) ++g_games;
    if (g_state.load(std::memory_order_acquire) != kWanted || !g_one.try_lock()) return;
    if (g_state.load() == kWanted) takeGuarded(sc);
    g_one.unlock();
}
inline HRESULT STDMETHODCALLTYPE onPresent(IDXGISwapChain* sc, UINT sync, UINT flags) {
    ++g_inside, shown(sc, flags);
    const HRESULT r = reinterpret_cast<PresentFn>(g_hooks[0].was)(sc, sync, flags);
    --g_inside;
    return r;
}
inline HRESULT STDMETHODCALLTYPE onPresent1(IDXGISwapChain1* sc, UINT sync, UINT flags, const DXGI_PRESENT_PARAMETERS* p) {
    ++g_inside, shown(sc, flags);
    const HRESULT r = reinterpret_cast<Present1Fn>(g_hooks[1].was)(sc, sync, flags, p);
    --g_inside;
    return r;
}
/// Both launchers get the game's interface as a picture of its own and lay it over the scene themselves, reading it through a
/// view written for every picture shown. An empty view reads as see-through, so the scene stays as it is. VODKA: a heap of 64,
/// next to others of that size (its panels', written now and then; the sharpening's, which has views for writing). Tequila: every
/// second view of its heap of 32 or 48.
inline bool interfaces(D3D12_CPU_DESCRIPTOR_HANDLE h) {
    if (const SIZE_T at = g_sheetAt.load(std::memory_order_acquire); at && h.ptr >= at && h.ptr < g_sheetEnd.load(std::memory_order_relaxed)) return (h.ptr - at) / g_step % 2 == 1;
    for (int i = 0; i < g_heaps; ++i) if (h.ptr >= g_views[i].from && h.ptr < g_views[i].to) {
        const uint32_t n = ++g_wrote[i];
        return n >= 8 && n * 2 >= g_games && !g_writable[i];
    }
    return false;
}
/// Two views written one after the other into such a heap, a picture shown each time, and none for writing: the one. With frame generation up to
/// four pictures are shown for each that is drawn, hence one in eight; and only while the menus are to be out, as the pictures are counted only then.
/// (Both by calm-syntax, who has tried it with 4x: issue 1.)
inline thread_local SIZE_T t_last = 0;
inline void learn(D3D12_CPU_DESCRIPTOR_HANDLE h) {
    const SIZE_T before = t_last;
    t_last = h.ptr;
    if (before + g_step != h.ptr) return;
    for (Sheet& s : g_sheets) {
        const SIZE_T at = s.at.load();
        if (!s.has(h.ptr) || (h.ptr - at) / g_step % 2 != 1) continue;
        const uint32_t n = ++s.pairs;
        if (n >= 8 && uint64_t(n) * 8 >= g_games && n <= g_games * 2 + 8 && !s.writable) g_sheetEnd.store(at + s.views.load() * g_step, std::memory_order_relaxed), g_sheetAt.store(at, std::memory_order_release);
    }
}
inline void STDMETHODCALLTYPE onView(ID3D12Device* d, ID3D12Resource* r, const D3D12_SHADER_RESOURCE_VIEW_DESC* v, D3D12_CPU_DESCRIPTOR_HANDLE h) {
    ++g_inside;
    if (g_tequila && hiding() && !g_sheetAt.load(std::memory_order_acquire)) learn(h);
    if (r && hiding() && interfaces(h)) {
        D3D12_SHADER_RESOURCE_VIEW_DESC plain{};
        plain.Format = DXGI_FORMAT_R8G8B8A8_UNORM, plain.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE2D, plain.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING, plain.Texture2D.MipLevels = 1;
        reinterpret_cast<ViewFn>(g_hooks[hView].was)(d, nullptr, v ? v : &plain, h), ++g_blanked;
    } else reinterpret_cast<ViewFn>(g_hooks[hView].was)(d, r, v, h);
    --g_inside;
}
inline void STDMETHODCALLTYPE onWritable(ID3D12Device* d, ID3D12Resource* r, ID3D12Resource* c, const D3D12_UNORDERED_ACCESS_VIEW_DESC* v, D3D12_CPU_DESCRIPTOR_HANDLE h) {
    ++g_inside;
    for (int i = 0; i < g_heaps; ++i) if (h.ptr >= g_views[i].from && h.ptr < g_views[i].to) g_writable[i] = true;
    if (g_tequila) for (Sheet& s : g_sheets) if (s.has(h.ptr)) s.writable = true;
    reinterpret_cast<WriteFn>(g_hooks[hWritable].was)(d, r, c, v, h);
    --g_inside;
}
/// Every heap that is asked where it begins, until Tequila's is known.
inline D3D12_CPU_DESCRIPTOR_HANDLE* STDMETHODCALLTYPE onStart(ID3D12DescriptorHeap* heap, D3D12_CPU_DESCRIPTOR_HANDLE* out) {
    ++g_inside;
    D3D12_CPU_DESCRIPTOR_HANDLE* const r = reinterpret_cast<StartFn>(g_hooks[hStart].was)(heap, out);
    if (!g_sheetAt.load(std::memory_order_acquire)) {
        const D3D12_DESCRIPTOR_HEAP_DESC d = heap->GetDesc();
        if (d.Type == D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV && (d.NumDescriptors == 32 || d.NumDescriptors == 48) && (d.Flags & D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE)) for (Sheet& s : g_sheets) {
            SIZE_T none = 0;
            if (s.at == r->ptr || s.at.compare_exchange_strong(none, r->ptr) || none == r->ptr) { s.views = d.NumDescriptors; break; }
        }
    }
    --g_inside;
    return r;
}

inline bool write(void** at, void* v) {
    DWORD old = 0;
    if (!VirtualProtect(at, sizeof(void*), PAGE_EXECUTE_READWRITE, &old)) return false;
    InterlockedExchangePointer(at, v);
    VirtualProtect(at, sizeof(void*), old, &old);
    return true;
}
inline bool put(int i, void* object, int slot, void* ours) {
    void** const at = *reinterpret_cast<void***>(object) + slot;
    g_hooks[i] = {at, *at, ours};
    if (write(at, ours)) return true;
    g_hooks[i] = {};
    return false;
}

/// The heaps of 64 views that the main program (VODKA) keeps for its own drawing: found by what they are.
inline int heapsOf(HMODULE program, void* heapVt, ID3D12DescriptorHeap** out, int cap) {
    const auto* const base = reinterpret_cast<const uint8_t*>(program);
    const auto* const nt = reinterpret_cast<const IMAGE_NT_HEADERS*>(base + reinterpret_cast<const IMAGE_DOS_HEADER*>(base)->e_lfanew);
    const IMAGE_SECTION_HEADER* s = IMAGE_FIRST_SECTION(nt);
    int n = 0;
    for (int i = 0; i < nt->FileHeader.NumberOfSections; ++i, ++s) {
        if (!(s->Characteristics & IMAGE_SCN_MEM_WRITE)) continue;
        for (size_t at = 0; at + 8 <= s->Misc.VirtualSize && n < cap; at += 8) {
            void *p = nullptr, *vt = nullptr;
            if (!peek(base + s->VirtualAddress + at, &p)) { at |= 0xFFF, at -= 7; continue; }
            if (reinterpret_cast<uintptr_t>(p) < 0x10000 || (reinterpret_cast<uintptr_t>(p) & 7) || reinterpret_cast<uintptr_t>(p) >> 47 || !peek(p, &vt) || vt != heapVt) continue;
            auto* const h = static_cast<ID3D12DescriptorHeap*>(p);
            const D3D12_DESCRIPTOR_HEAP_DESC d = h->GetDesc();
            if (d.Type != D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV || d.NumDescriptors != 64 || !(d.Flags & D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE)) continue;
            bool known = false;
            for (int k = 0; k < n; ++k) known |= out[k] == h;
            if (!known) out[n++] = h;
        }
    }
    return n;
}
inline int heapsGuarded(HMODULE m, void* vt, ID3D12DescriptorHeap** out, int cap) { __try { return heapsOf(m, vt, out, cap); } __except (EXCEPTION_EXECUTE_HANDLER) { return 0; } }

/// The hooks go in. `why` says what is missing.
inline bool open(std::string& why) {
    if (g_in) return true;
    const HMODULE d3d = GetModuleHandleW(L"d3d12.dll"), dxgi = GetModuleHandleW(L"dxgi.dll");
    const auto device = d3d ? reinterpret_cast<PFN_D3D12_CREATE_DEVICE>(reinterpret_cast<void*>(GetProcAddress(d3d, "D3D12CreateDevice"))) : nullptr;
    const auto factory = dxgi ? reinterpret_cast<HRESULT(WINAPI*)(REFIID, void**)>(reinterpret_cast<void*>(GetProcAddress(dxgi, "CreateDXGIFactory1"))) : nullptr;
    if (!device || !factory) return why = "no Direct3D 12 here", false;
    WNDCLASSW wc{};
    wc.lpfnWndProc = DefWindowProcW, wc.hInstance = GetModuleHandleW(nullptr), wc.lpszClassName = L"Photo4KProbe";
    RegisterClassW(&wc);
    const HWND wnd = CreateWindowExW(0, wc.lpszClassName, L"", WS_OVERLAPPED, 0, 0, 64, 64, nullptr, nullptr, wc.hInstance, nullptr);
    ID3D12Device* dev = nullptr; ID3D12CommandQueue* queue = nullptr; IDXGIFactory4* f = nullptr; IDXGISwapChain1* sc = nullptr; ID3D12DescriptorHeap *heap = nullptr, *found[8] = {};
    const D3D12_COMMAND_QUEUE_DESC qd{D3D12_COMMAND_LIST_TYPE_DIRECT, 0, D3D12_COMMAND_QUEUE_FLAG_NONE, 0};
    const D3D12_DESCRIPTOR_HEAP_DESC hd{D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 1, D3D12_DESCRIPTOR_HEAP_FLAG_NONE, 0};
    DXGI_SWAP_CHAIN_DESC1 sd{};
    sd.Width = sd.Height = 64, sd.Format = DXGI_FORMAT_R8G8B8A8_UNORM, sd.SampleDesc.Count = 1, sd.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT, sd.BufferCount = 2, sd.SwapEffect = DXGI_SWAP_EFFECT_FLIP_DISCARD;
    why.clear();
    if (!wnd || FAILED(device(nullptr, D3D_FEATURE_LEVEL_11_0, IID_PPV_ARGS(&dev)))) why = "no device";
    else if (FAILED(dev->CreateCommandQueue(&qd, IID_PPV_ARGS(&queue))) || FAILED(dev->CreateDescriptorHeap(&hd, IID_PPV_ARGS(&heap)))) why = "no queue";
    else if (FAILED(factory(IID_PPV_ARGS(&f))) || FAILED(f->CreateSwapChainForHwnd(queue, wnd, &sd, nullptr, nullptr, &sc))) why = "no swap chain";
    else {
        g_chainVt = *reinterpret_cast<void**>(sc), g_queueVt = *reinterpret_cast<void**>(queue), g_queueAt = 0;
        for (size_t at = 8; at < 0x800 && !g_queueAt; at += 8) { void* p = nullptr; if (!peek(reinterpret_cast<uint8_t*>(sc) + at, &p)) break; if (p == queue) g_queueAt = at; }
        g_heaps = 0;
        wchar_t exe[MAX_PATH] = {};
        GetModuleFileNameW(nullptr, exe, MAX_PATH);
        g_tequila = g_asTequila || GetModuleHandleW(L"tequila_native.dll") || wcsstr(_wcslwr(wcsrchr(exe, L'\\') ? wcsrchr(exe, L'\\') : exe), L"tequila");
        const int n = g_tequila ? 0 : heapsGuarded(GetModuleHandleW(nullptr), *reinterpret_cast<void**>(heap), found, 8);
        ID3D12Device* theirs = nullptr;
        for (int i = 0; i < n; ++i) {
            if (!theirs && FAILED(found[i]->GetDevice(IID_PPV_ARGS(&theirs)))) continue;
            const SIZE_T from = found[i]->GetCPUDescriptorHandleForHeapStart().ptr;
            g_writable[g_heaps] = false;
            g_views[g_heaps++] = {from, from + SIZE_T{64} * theirs->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)};
        }
        if (!g_queueAt) why = "the queue is not in the swap chain";
        else if (!put(hPresent, sc, 8, reinterpret_cast<void*>(&onPresent)) || !put(hPresent1, sc, 22, reinterpret_cast<void*>(&onPresent1))) why = "the hook did not go in";
        else {
            g_sheetAt = 0, g_step = dev->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
            if (theirs || g_tequila) {
                put(hView, theirs ? theirs : dev, 18, reinterpret_cast<void*>(&onView)), put(hWritable, theirs ? theirs : dev, 19, reinterpret_cast<void*>(&onWritable));
                if (g_tequila) put(hStart, heap, 9, reinterpret_cast<void*>(&onStart));
            }
        }
        drop(theirs);
        g_in = why.empty();
    }
    drop(sc), drop(f), drop(heap), drop(queue), drop(dev);
    if (wnd) DestroyWindow(wnd);
    return g_in;
}
/// The hooks come out. If someone else has put theirs over ours meanwhile, this module stays in memory for good.
inline void close() {
    g_hide = false;
    if (!g_in || g_stuck) return;  // never tried again: the waits below would come with every picture (11 a second, 2026-12-27)
    int wanted = kWanted;
    g_state.compare_exchange_strong(wanted, kIdle);
    // all of them or none: with someone else's over one of ours, the rest has to go on working for the next time
    bool stay = false;
    for (const Hook& h : g_hooks) stay |= h.at && *h.at != h.ours;
    if (!stay) {
        for (const Hook& h : g_hooks) if (h.at) stay |= !write(h.at, h.was);
        for (int i = 0; i < 400 && g_inside.load(); ++i) Sleep(5);
        stay |= g_inside.load() != 0;
        Sleep(60);  // a call that was just about to come in, or just out
        if (stay) for (const Hook& h : g_hooks) if (h.at) write(h.at, h.ours);
    }
    if (stay) { g_stuck = true; HMODULE me = nullptr; GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN, reinterpret_cast<LPCWSTR>(&g_in), &me); return; }
    for (Hook& h : g_hooks) h = {};
    for (Sheet& s : g_sheets) s.at = 0, s.views = 0, s.pairs = 0, s.writable = false;
    g_sheetAt = 0, g_tequila = false;
    const std::lock_guard<std::mutex> l(g_one);
    for (int i = 0; i < 400 && g_copy.at > 0 && !arrived(); ++i) Sleep(5);
    if (g_copy.at > 0 && !arrived()) g_copy = Copy{}; else g_copy.clear();  // what the card still uses is never given back
    if (g_event) CloseHandle(g_event), g_event = nullptr;
    g_px = {}, g_state = kIdle, g_heaps = 0, g_in = false;
}
/// From now on the interface is kept out.
inline void hide() { for (auto& n : g_wrote) n = 0; for (Sheet& s : g_sheets) s.pairs = 0; g_blanked = 0, g_games = 0, g_paused = false, g_hide = true; }
/// Black but for a tenth at most: a panel of the launcher may lie over it.
inline bool black(const std::vector<uint8_t>& px = g_px) {
    size_t lit = 0;
    for (size_t i = 0; i + 3 < px.size(); i += 4) lit += px[i] >= 3 || px[i + 1] >= 3 || px[i + 2] >= 3;
    return lit * 40 <= px.size();
}
inline void ask() { g_state.store(kWanted, std::memory_order_release); }
inline bool done() { const int s = g_state.load(std::memory_order_acquire); return s == kThere || s == kFailed; }
}  // namespace grab
