/* Test program: window, text entry, button, typed text echo, sound, architecture report. */
#define UNICODE
#include <windows.h>
#include <mmsystem.h>
#include <stdio.h>
static HWND edit, out;
static int clicks;
static void tone(void) {
    static short pcm[44100];
    static WAVEHDR h;
    static HWAVEOUT w;
    WAVEFORMATEX f = {WAVE_FORMAT_PCM, 1, 44100, 88200, 2, 16, 0};
    for (int i = 0; i < 44100; i++) pcm[i] = ((i / 50) & 1) ? 8000 : -8000;
    if (!w && waveOutOpen(&w, WAVE_MAPPER, &f, 0, 0, 0)) return;
    h.lpData = (char *)pcm; h.dwBufferLength = sizeof pcm;
    waveOutPrepareHeader(w, &h, sizeof h); waveOutWrite(w, &h, sizeof h);
}
static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l) {
    if (m == WM_CREATE) {
        edit = CreateWindow(L"EDIT", L"", WS_CHILD | WS_VISIBLE | WS_BORDER, 20, 60, 360, 28, h, 0, 0, 0);
        CreateWindow(L"BUTTON", L"Press me", WS_CHILD | WS_VISIBLE, 20, 100, 120, 32, h, (HMENU)1, 0, 0);
        out = CreateWindow(L"STATIC", L"waiting", WS_CHILD | WS_VISIBLE, 20, 150, 400, 24, h, 0, 0, 0);
        SetFocus(edit);
    } else if (m == WM_COMMAND && LOWORD(w) == 1) {
        wchar_t t[200], b[260];
        GetWindowText(edit, t, 200);
        swprintf(b, 260, L"click %d text=[%ls]", ++clicks, t);
        SetWindowText(out, b); SetWindowText(h, b); tone(); SetFocus(edit);
    } else if (m == WM_PAINT) {
        PAINTSTRUCT p; HDC d = BeginPaint(h, &p);
        wchar_t b[100]; SYSTEMTIME s; GetLocalTime(&s); (void)s;
        int n = swprintf(b, 100, L"WinOS test, %d-bit process", (int)sizeof(void *) * 8);
        SetBkMode(d, TRANSPARENT); TextOut(d, 20, 20, b, n);
        for (int i = 0; i < 256; i++) { HBRUSH c = CreateSolidBrush(RGB(i, 0, 255 - i)); RECT r = {20 + i, 190, 21 + i, 220}; FillRect(d, &r, c); DeleteObject(c); }
        EndPaint(h, &p); return 0;
    } else if (m == WM_DESTROY) PostQuitMessage(7);
    return DefWindowProc(h, m, w, l);
}
int WINAPI WinMain(HINSTANCE i, HINSTANCE p, LPSTR c, int s) {
    WNDCLASS k = {0}; k.lpfnWndProc = proc; k.hInstance = i; k.lpszClassName = L"WinOSTest";
    k.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1); k.hIcon = LoadIcon(i, MAKEINTRESOURCE(1)); k.hCursor = LoadCursor(0, IDC_ARROW);
    RegisterClass(&k);
    ShowWindow(CreateWindow(L"WinOSTest", L"WinOS Test", WS_OVERLAPPEDWINDOW, 60, 40, 460, 300, 0, 0, i, 0), s);
    MSG m; while (GetMessage(&m, 0, 0, 0) > 0) { TranslateMessage(&m); DispatchMessage(&m); }
    return (int)m.wParam;
}
