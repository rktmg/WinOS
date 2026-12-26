// Draws a triangle with OpenGL and puts the version, renderer and the centre pixel in the window title.
#include <windows.h>
#include <GL/gl.h>
#include <stdio.h>
int WINAPI WinMain(HINSTANCE i, HINSTANCE prev, LPSTR arg, int show) {
    (void)prev; (void)arg; (void)show;
    WNDCLASSA k = {0}; k.style = CS_OWNDC; k.lpfnWndProc = DefWindowProcA; k.hInstance = i; k.lpszClassName = "GLTest"; RegisterClassA(&k);
    HWND h = CreateWindowA("GLTest", "GL starting", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 40, 40, 400, 340, 0, 0, i, 0);
    HDC dc = GetDC(h);
    PIXELFORMATDESCRIPTOR p = {sizeof p, 1, PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER, PFD_TYPE_RGBA, 32};
    p.cDepthBits = 24;
    int pf = ChoosePixelFormat(dc, &p);
    HGLRC rc = pf && SetPixelFormat(dc, pf, &p) ? wglCreateContext(dc) : 0;
    if (!rc || !wglMakeCurrent(dc, rc)) SetWindowTextA(h, "GL failed");
    unsigned char px[4] = {0}; char t[300]; MSG m;
    for (;;) {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) DispatchMessageA(&m);
        if (!rc) { Sleep(50); continue; }
        glClearColor(0.1f, 0.2f, 0.4f, 1); glClear(GL_COLOR_BUFFER_BIT);
        glBegin(GL_TRIANGLES);
        glColor3f(1, 0, 0); glVertex2f(-0.8f, -0.8f); glColor3f(0, 1, 0); glVertex2f(0.8f, -0.8f); glColor3f(0, 0, 1); glVertex2f(0, 0.8f);
        glEnd();
        RECT r; GetClientRect(h, &r); glReadPixels(r.right / 2, r.bottom / 2, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, px);
        SwapBuffers(dc);
        snprintf(t, sizeof t, "GL %.3s %.8s centre %d,%d,%d", (const char *)glGetString(GL_VERSION), (const char *)glGetString(GL_RENDERER), px[0], px[1], px[2]);
        SetWindowTextA(h, t);
    }
}
