// Asks for sound formats with many channels, as JUCE programs do. This crashed Wine 10.10's ALSA driver.
#define COBJMACROS
#define INITGUID
#include <windows.h>
#include <mmdeviceapi.h>
#include <audioclient.h>
#include <stdio.h>
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  IMMDeviceEnumerator *e = 0; IMMDevice *dev = 0; IAudioClient *cl = 0; char t[120]; int ok = 0, asked = 0;
  CoInitialize(0);
  CoCreateInstance(&CLSID_MMDeviceEnumerator, 0, CLSCTX_ALL, &IID_IMMDeviceEnumerator, (void **)&e);
  if (e) IMMDeviceEnumerator_GetDefaultAudioEndpoint(e, eRender, eConsole, &dev);
  if (dev) IMMDevice_Activate(dev, &IID_IAudioClient, CLSCTX_ALL, 0, (void **)&cl);
  for (int n = 1; cl && n <= 128; n++) {
    WAVEFORMATEXTENSIBLE f = {{WAVE_FORMAT_EXTENSIBLE, n, 48000, 48000 * n * 4, n * 4, 32, 22}, {32}, 0, KSDATAFORMAT_SUBTYPE_IEEE_FLOAT};
    WAVEFORMATEX *near_ = 0;
    ok += IAudioClient_IsFormatSupported(cl, AUDCLNT_SHAREMODE_SHARED, &f.Format, &near_) == S_OK; asked++;
    CoTaskMemFree(near_);
  }
  sprintf(t, "asked %d supported %s", asked, ok > 0 && ok < 9 ? "few" : ok ? "too many" : "none");
  CreateWindowA("STATIC", t, WS_OVERLAPPEDWINDOW | WS_VISIBLE, 50, 50, 400, 100, 0, 0, a, 0);
  for (MSG m; GetMessageA(&m, 0, 0, 0) > 0;) DispatchMessageA(&m);
  return 0;
}
