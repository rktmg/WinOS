// Crashes before it shows a window.
#include <windows.h>
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) { return *(volatile int *)0; }
