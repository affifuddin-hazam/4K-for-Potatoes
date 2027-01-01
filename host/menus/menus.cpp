// The menus kept out of the picture, with a launcher that draws as Tequila does: one heap of 32 views (1.0) or of 48 (1.1.0), two written for each
// picture shown, among heaps that are not it. On the first graphics card, as the plugin looks there, too. "menus.exe": every line has to say ok.
#include "../../shell/grab.h"
#include <cstdio>
using namespace grab;
template <class T> void need(HRESULT hr, T*) { if (FAILED(hr)) { printf("failed: %08lx\n", hr); ExitProcess(3); } }
static ID3D12DescriptorHeap* heapOf(ID3D12Device* d, UINT n) {
    const D3D12_DESCRIPTOR_HEAP_DESC h{D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, n, D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, 0};
    ID3D12DescriptorHeap* p = nullptr; need(d->CreateDescriptorHeap(&h, IID_PPV_ARGS(&p)), p); return p;
}
int main() {
    HMODULE d3d = LoadLibraryW(L"d3d12.dll"), gi = LoadLibraryW(L"dxgi.dll");
    auto device = reinterpret_cast<PFN_D3D12_CREATE_DEVICE>(reinterpret_cast<void*>(GetProcAddress(d3d, "D3D12CreateDevice")));
    auto factory = reinterpret_cast<HRESULT(WINAPI*)(REFIID, void**)>(reinterpret_cast<void*>(GetProcAddress(gi, "CreateDXGIFactory1")));
    IDXGIFactory4* f = nullptr; need(factory(IID_PPV_ARGS(&f)), f);

    ID3D12Device* d = nullptr; need(device(nullptr, D3D_FEATURE_LEVEL_11_0, IID_PPV_ARGS(&d)), d);
    ID3D12CommandQueue* q = nullptr; const D3D12_COMMAND_QUEUE_DESC qd{}; need(d->CreateCommandQueue(&qd, IID_PPV_ARGS(&q)), q);
    WNDCLASSW wc{}; wc.lpfnWndProc = DefWindowProcW, wc.lpszClassName = L"menus"; RegisterClassW(&wc);
    HWND w = CreateWindowExW(0, L"menus", L"", WS_OVERLAPPEDWINDOW, 0, 0, 640, 360, nullptr, nullptr, nullptr, nullptr);
    DXGI_SWAP_CHAIN_DESC1 sd{}; sd.Width = 640, sd.Height = 360, sd.Format = DXGI_FORMAT_R8G8B8A8_UNORM, sd.SampleDesc.Count = 1, sd.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT, sd.BufferCount = 2, sd.SwapEffect = DXGI_SWAP_EFFECT_FLIP_DISCARD;
    IDXGISwapChain1* sc = nullptr; need(f->CreateSwapChainForHwnd(q, w, &sd, nullptr, nullptr, &sc), sc);
    ID3D12Resource* t = nullptr; D3D12_HEAP_PROPERTIES hp{}; hp.Type = D3D12_HEAP_TYPE_DEFAULT;
    D3D12_RESOURCE_DESC rd{}; rd.Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE2D, rd.Width = rd.Height = 64, rd.DepthOrArraySize = rd.MipLevels = 1, rd.Format = DXGI_FORMAT_R8G8B8A8_UNORM, rd.SampleDesc.Count = 1, rd.Flags = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
    need(d->CreateCommittedResource(&hp, D3D12_HEAP_FLAG_NONE, &rd, D3D12_RESOURCE_STATE_COMMON, nullptr, IID_PPV_ARGS(&t)), t);
    const SIZE_T step = d->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
    int bad = 0;
    // size, how many draws a picture (the window, the picture beside it, what is under a panel), whether it has to be found
    // and how many pictures are shown for each one drawn (frame generation)
    struct Case { UINT size, draws; bool found; UINT shown; } cases[] = {{32, 1, true, 1}, {32, 2, true, 1}, {48, 1, true, 1}, {48, 2, true, 1}, {48, 3, true, 1}, {40, 1, false, 1}, {32, 1, true, 4}, {48, 1, true, 2}, {48, 1, true, 4}, {48, 3, true, 4}};
    for (const Case& c : cases) {
        ID3D12DescriptorHeap *its = heapOf(d, c.size), *writes = heapOf(d, c.size), *seldom = heapOf(d, c.size);
        g_asTequila = true;
        std::string why;
        if (!open(why)) { printf("not open: %s\n", why.c_str()); return 2; }
        // (A heap that is written to while nothing is hidden yet is not found by that.)
        for (UINT n = 0; n < 12; ++n) {
            const SIZE_T at = seldom->GetCPUDescriptorHandleForHeapStart().ptr;
            d->CreateShaderResourceView(t, nullptr, {at}), d->CreateShaderResourceView(t, nullptr, {at + step});
        }
        hide();
        uint32_t blanked = 0; bool others = false;
        for (UINT n = 0; n < 60; ++n) {
            const auto pair = [&](ID3D12DescriptorHeap* h, UINT slot, bool writable) {
                const SIZE_T at = h->GetCPUDescriptorHandleForHeapStart().ptr + step * slot;
                const uint32_t before = g_blanked.load();
                if (writable) d->CreateUnorderedAccessView(t, nullptr, nullptr, {at + 2 * step});
                d->CreateShaderResourceView(t, nullptr, {at}), d->CreateShaderResourceView(t, nullptr, {at + step});
                return g_blanked.load() - before;
            };
            others |= pair(writes, 0, true) != 0;
            if (n % 10 == 0) others |= pair(seldom, 2, false) != 0;
            uint32_t now = 0;
            for (UINT k = 0; k < c.draws; ++k) now += pair(its, 2 * (8 * k + n % 8), false);
            if (n >= 40) blanked += now;
            for (UINT k = 0; k < c.shown; ++k) sc->Present(0, 0);
        }
        // (Views past its end are someone else's.)
        const bool right = !others && blanked == (c.found ? 20 * c.draws : 0) && (!c.found || g_sheetEnd.load() - g_sheetAt.load() == c.size * step);
        printf("%s: heap of %u, %u draws, shown %u times: %u interfaces emptied in 20 pictures\n", right ? "ok" : "WRONG", c.size, c.draws, c.shown, blanked);
        bad += !right;
        grab::close();
        if (g_in || g_stuck) { printf("WRONG: the hooks stayed\n"); ++bad; }
        drop(its), drop(writes), drop(seldom);
    }
    return bad ? 1 : 0;
}
