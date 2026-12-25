/* Shows XInput controller state in the window title. */
#include <windows.h>
#include <xinput.h>
#include <stdio.h>
int WINAPI WinMain(HINSTANCE i, HINSTANCE p, LPSTR c, int s) {
    HWND h = CreateWindowA("STATIC", "pad", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 40, 40, 400, 200, 0, 0, i, 0);
    for (;;) {
        MSG m; while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) DispatchMessageA(&m);
        XINPUT_STATE x; DWORD r = XInputGetState(0, &x); char t[160];
        sprintf(t, "pad result=%lu buttons=%04x lx=%d ly=%d", r, r ? 0 : x.Gamepad.wButtons, r ? 0 : x.Gamepad.sThumbLX, r ? 0 : x.Gamepad.sThumbLY);
        SetWindowTextA(h, t); Sleep(100);
    }
}
