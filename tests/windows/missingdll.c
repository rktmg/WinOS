// Needs a library that does not exist, like a program copied without its folder.
#include <windows.h>
__declspec(dllimport) int nothere(void);
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) { return nothere(); }
