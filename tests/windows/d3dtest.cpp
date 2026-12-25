// Draws with Direct3D 9 or 11 (argument "11") and shows the frame count in the title.
#include <windows.h>
#include <d3d9.h>
#include <d3d11.h>
#include <math.h>
#include <stdio.h>
static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l) { if (m == WM_DESTROY) PostQuitMessage(0); return DefWindowProcA(h, m, w, l); }
struct V { float x, y, z, rhw; DWORD c; };
int WINAPI WinMain(HINSTANCE i, HINSTANCE, LPSTR arg, int) {
    WNDCLASSA k = {}; k.lpfnWndProc = proc; k.hInstance = i; k.lpszClassName = "D3DTest"; RegisterClassA(&k);
    HWND h = CreateWindowA("D3DTest", "D3D starting", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 40, 40, 640, 480, 0, 0, i, 0);
    bool eleven = strstr(arg, "11") != 0; char t[200];
    IDirect3DDevice9 *d9 = 0; ID3D11Device *d11 = 0; ID3D11DeviceContext *cx = 0; IDXGISwapChain *sc = 0; ID3D11RenderTargetView *rt = 0;
    if (eleven) {
        DXGI_SWAP_CHAIN_DESC s = {}; s.BufferCount = 2; s.BufferDesc.Format = DXGI_FORMAT_B8G8R8A8_UNORM; s.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
        s.OutputWindow = h; s.SampleDesc.Count = 1; s.Windowed = TRUE; s.SwapEffect = DXGI_SWAP_EFFECT_DISCARD;
        HRESULT r = D3D11CreateDeviceAndSwapChain(0, D3D_DRIVER_TYPE_HARDWARE, 0, 0, 0, 0, D3D11_SDK_VERSION, &s, &sc, &d11, 0, &cx);
        if (FAILED(r)) { sprintf(t, "D3D11 failed %08lx", r); SetWindowTextA(h, t); }
        else { ID3D11Texture2D *b; sc->GetBuffer(0, __uuidof(ID3D11Texture2D), (void **)&b); d11->CreateRenderTargetView(b, 0, &rt); b->Release(); }
    } else {
        IDirect3D9 *d = Direct3DCreate9(D3D_SDK_VERSION); D3DPRESENT_PARAMETERS p = {}; p.Windowed = TRUE; p.SwapEffect = D3DSWAPEFFECT_DISCARD; p.hDeviceWindow = h;
        HRESULT r = d ? d->CreateDevice(0, D3DDEVTYPE_HAL, h, D3DCREATE_HARDWARE_VERTEXPROCESSING, &p, &d9) : E_FAIL;
        if (FAILED(r)) { sprintf(t, "D3D9 failed %08lx", r); SetWindowTextA(h, t); }
    }
    MSG m; int n = 0;
    for (;;) {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) { if (m.message == WM_QUIT) return 0; DispatchMessageA(&m); }
        float a = n * 0.02f;
        if (d9) {
            V v[3]; for (int q = 0; q < 3; q++) { float b = a + q * 2.0944f; v[q] = {310 + 180 * sinf(b), 220 - 180 * cosf(b), 0.5f, 1, q == 0 ? 0xffff4040 : q == 1 ? 0xff40ff40 : 0xff4040ff}; }
            d9->Clear(0, 0, D3DCLEAR_TARGET, 0xff203040, 1, 0); d9->BeginScene(); d9->SetRenderState(D3DRS_LIGHTING, 0); d9->SetRenderState(D3DRS_CULLMODE, D3DCULL_NONE);
            d9->SetFVF(D3DFVF_XYZRHW | D3DFVF_DIFFUSE); d9->DrawPrimitiveUP(D3DPT_TRIANGLELIST, 1, v, sizeof(V)); d9->EndScene(); d9->Present(0, 0, 0, 0);
        } else if (rt) { float c[4] = {0.5f + 0.5f * sinf(a), 0.6f, 0.2f, 1}; cx->OMSetRenderTargets(1, &rt, 0); cx->ClearRenderTargetView(rt, c); sc->Present(1, 0); }
        else Sleep(50);
        if (++n % 30 == 0 && (d9 || rt)) { sprintf(t, "D3D%s frame %d", eleven ? "11" : "9", n); SetWindowTextA(h, t); }
    }
}
