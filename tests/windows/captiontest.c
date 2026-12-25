/* Compares where Wine draws the title buttons with where a click counts, pixel by pixel.
   The result becomes the window title. A click on a button is reported instead of carried out. */
#include <windows.h>
#include <stdio.h>

static HWND win, tool;
static char result[400] = "measuring";

static void show(void)
{
    FILE *f = fopen("D:\\caption-result.txt", "a");
    SetWindowTextA(win, result);
    if (f) {
        fprintf(f, "%s\n", result);
        fclose(f);
    }
}

/* Finds the raised edges: a light column starts a button and a dark one ends it. */
static int buttons(HWND w, int top, int bottom, int out[8][2])
{
    HDC dc = GetWindowDC(w);
    RECT r;
    COLORREF light = GetSysColor(COLOR_3DLIGHT), dark = GetSysColor(COLOR_3DDKSHADOW);
    int n = 0, start = -1;
    GetWindowRect(w, &r);
    for (int x = 4; x < r.right - r.left - 3 && n < 8; x++) {
        int l = 1, d = 1;
        for (int y = top; y < bottom; y++) {
            COLORREF c = GetPixel(dc, x, y);
            l &= c == light;
            d &= c == dark;
        }
        if (l && start < 0) start = x;
        if (d && start >= 0) {
            out[n][0] = start;
            out[n++][1] = x;
            start = -1;
        }
    }
    ReleaseDC(w, dc);
    return n;
}
static int hit(HWND w, int x, int y)
{
    RECT r;
    GetWindowRect(w, &r);
    return (int)SendMessageA(w, WM_NCHITTEST, 0, MAKELPARAM(r.left + x, r.top + y));
}
static void measure(void)
{
    static const int want[3] = { HTMINBUTTON, HTMAXBUTTON, HTCLOSE };
    static const char *names[3] = { "min", "max", "close" };
    int b[8][2], n = buttons(win, 10, 22, b), wrong = 0, cap = GetSystemMetrics(SM_CYCAPTION), t[8][2], m;
    char *o = result;
    RECT c;
    GetClientRect(win, &c);
    o += sprintf(o, "caption %d width %d client %ldx%ld buttons %d", cap, GetSystemMetrics(SM_CXSIZE), c.right, c.bottom, n);
    for (int i = 0; i < n && n == 3; i++) {
        int bad = 0;
        for (int x = b[i][0]; x <= b[i][1]; x++) bad += hit(win, x, 16) != want[i];
        o += sprintf(o, " %s %d-%d wrong %d", names[i], b[i][0], b[i][1], bad);
        wrong += bad;
    }
    o += sprintf(o, " total %d", n == 3 ? wrong : -1);
    /* The small close button of a tool window: how far beside it a click still closes. */
    m = buttons(tool, 9, 14, t);
    if (m == 1) {
        int x = t[0][0];
        while (x > 4 && hit(tool, x - 1, 11) == HTCLOSE) x--;
        o += sprintf(o, " tool %d-%d from %d", t[0][0], t[0][1], x);
    }
    show();
}
static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    switch (m) {
    case WM_TIMER:
        KillTimer(w, 1);
        measure();
        return 0;
    case WM_SYSCOMMAND:
        if (w == win) {
            const char *n = (wp & 0xfff0) == SC_CLOSE ? "CLOSE" : (wp & 0xfff0) == SC_MAXIMIZE ? "MAX" : (wp & 0xfff0) == SC_MINIMIZE ? "MIN" : NULL;
            if (n) {
                sprintf(result + strlen(result), " clicked=%s", n);
                show();
                return 0;
            }
        }
        break;
    case WM_DESTROY:
        if (w == win) PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcA(w, m, wp, lp);
}
int WINAPI WinMain(HINSTANCE h, HINSTANCE p, LPSTR cmd, int s)
{
    WNDCLASSA c = { 0 };
    MSG m;
    c.lpfnWndProc = proc;
    c.hInstance = h;
    c.lpszClassName = "captiontest";
    c.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    c.hCursor = LoadCursor(0, IDC_ARROW);
    RegisterClassA(&c);
    tool = CreateWindowExA(WS_EX_TOOLWINDOW, "captiontest", "tool", WS_CAPTION | WS_SYSMENU | WS_VISIBLE, 60, 420, 300, 120, 0, 0, h, 0);
    win = CreateWindowA("captiontest", "measuring", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 40, 40, 700, 300, 0, 0, h, 0);
    SetForegroundWindow(win);
    SetTimer(win, 1, 1500, NULL);
    while (GetMessageA(&m, 0, 0, 0)) { TranslateMessage(&m); DispatchMessageA(&m); }
    return 0;
}
