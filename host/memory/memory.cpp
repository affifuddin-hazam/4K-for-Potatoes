// What the plugin is told of the graphics card's memory, before and after 256 MB of it are taken.
#include <windows.h>
#include <d3d12.h>
#include <cstdio>
#pragma comment(lib, "d3d12")
#pragma comment(lib, "dxgi")
#pragma comment(lib, "user32")
extern "C" bool shell_memory(unsigned long long* used, unsigned long long* may);
int main() {
    ID3D12Device* d = nullptr; ID3D12Heap* h = nullptr; unsigned long long a = 0, b = 0, may = 0;
    if (FAILED(D3D12CreateDevice(nullptr, D3D_FEATURE_LEVEL_12_0, IID_PPV_ARGS(&d)))) return 2;
    shell_memory(&a, &may);
    D3D12_HEAP_DESC t{}; t.SizeInBytes = 256ull << 20; t.Properties.Type = D3D12_HEAP_TYPE_DEFAULT; t.Flags = D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS;
    if (FAILED(d->CreateHeap(&t, IID_PPV_ARGS(&h)))) return 3;
    const bool ok = shell_memory(&b, &may) && b - a >= t.SizeInBytes && may > b;
    printf("%s: %llu MB, then %llu MB, of %llu MB\n", ok ? "ok" : "WRONG", a >> 20, b >> 20, may >> 20);
    return !ok;
}
