/* WinOS host interface of the Vortek Vulkan server (LGPL-2.1, see third_party/vortek). */
#ifndef WINOS_VK_H
#define WINOS_VK_H
#include <stddef.h>
#include <stdint.h>

typedef struct WinosVkHost {
    void* user;
    /* Stores the window's size, or leaves zeros when there is no such window. */
    void (*window_size)(void* user, uint32_t window, int16_t out[2]);
    /* One finished frame, width*height*4 bytes, valid only during the call. */
    void (*present)(void* user, uint32_t window, const void* pixels, uint32_t width, uint32_t height, int rgba);
} WinosVkHost;

typedef struct WinosVkOptions {
    uint16_t max_framerate; /* 0: no limit */
} WinosVkOptions;

#define WINOS_VK_API __attribute__((visibility("default")))
/* Listens on a UNIX socket and serves guest drivers. vulkan_library NULL means the system loader. Returns 0 on success. */
WINOS_VK_API int winos_vk_start(const char* socket_path, const char* vulkan_library, const char* cache_dir, const WinosVkOptions* options, const WinosVkHost* host);
WINOS_VK_API void winos_vk_stop(void);
/* Writes "key=value" lines describing the first Vulkan device. Returns 0 when a device was found. */
WINOS_VK_API int winos_vk_probe(const char* vulkan_library, char* out, size_t len);
#endif
