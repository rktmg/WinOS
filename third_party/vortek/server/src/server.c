/* WinOS: socket server and capability probe for the Vortek bridge (LGPL-2.1).
   Replaces the Java component and JNI entry points of the original. */
#include <dlfcn.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <stdio.h>
#include <sys/stat.h>

#include "vk_context.h"
#include "vortek_serializer.h"
#include "request_handler.h"
#include "vulkan_helper.h"
#include "winos_vk.h"

#define REQUEST_CODE_CREATE_CONTEXT 1
#define REQUEST_CODE_SEND_EXTRA_DATA 2
#define MAX_CLIENTS 16

VulkanWrapper vulkanWrapper = {0};
bool vortekSerializerCastVkObject = true;
char wvk_cache_dir[256] = "/tmp";

static struct {
    pthread_mutex_t lock;
    pthread_t acceptThread;
    int listenFd;
    int clients[MAX_CLIENTS];
    pthread_t threads[MAX_CLIENTS];
    bool used[MAX_CLIENTS], done[MAX_CLIENTS];
    WinosVkHost host;
    WinosVkOptions options;
    char path[108];
} server = {.lock = PTHREAD_MUTEX_INITIALIZER, .listenFd = -1};

static void* openLibrary(const char* path) {
    void* lib = dlopen(path && path[0] ? path : LIBVULKAN_PATH, RTLD_NOW | RTLD_LOCAL);
    if (!lib) println("vortek: unable to open libvulkan: %s", dlerror());
    return lib;
}

static bool readAll(int fd, void* data, int length) {
    char* p = data;
    while (length > 0) {
        ssize_t n = read(fd, p, length);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) return false;
        p += n;
        length -= n;
    }
    return true;
}

static void* clientThread(void* param) {
    int slot = (int)(intptr_t)param;
    int fd = server.clients[slot];
    VkContext* context = NULL;
    int32_t header[2];

    while (readAll(fd, header, sizeof(header))) {
        int32_t code = header[0], length = header[1];
        if (code == REQUEST_CODE_CREATE_CONTEXT && !context) {
            context = createVkContext(fd, &server.options, &server.host);
            if (!context) break;
        }
        else if (context && code > INT16_MAX && (code >> 16) == REQUEST_CODE_SEND_EXTRA_DATA) {
            if (length < 0 || !handleExtraDataRequest(context, code & 0xffff, length)) break;
        }
        else break;
    }

    if (context) destroyVkContext(context);
    pthread_mutex_lock(&server.lock);
    server.done[slot] = true;
    shutdown(fd, SHUT_RDWR);
    pthread_mutex_unlock(&server.lock);
    return NULL;
}

/* Joins finished clients. Call with the lock held. */
static void reap(bool all) {
    for (int i = 0; i < MAX_CLIENTS; i++) {
        if (!server.used[i] || (!all && !server.done[i])) continue;
        if (all) shutdown(server.clients[i], SHUT_RDWR);
        pthread_mutex_unlock(&server.lock);
        pthread_join(server.threads[i], NULL);
        pthread_mutex_lock(&server.lock);
        close(server.clients[i]);
        server.used[i] = server.done[i] = false;
    }
}

static void* acceptThread(void* param) {
    int listenFd = (int)(intptr_t)param;
    for (;;) {
        int fd = accept(listenFd, NULL, NULL);
        if (fd < 0) {
            if (errno == EINTR) continue;
            break;
        }
        pthread_mutex_lock(&server.lock);
        reap(false);
        int slot = -1;
        for (int i = 0; i < MAX_CLIENTS && slot < 0; i++) if (!server.used[i]) slot = i;
        if (slot >= 0) {
            server.clients[slot] = fd;
            server.used[slot] = true;
            server.done[slot] = false;
            if (pthread_create(&server.threads[slot], NULL, clientThread, (void*)(intptr_t)slot) != 0) {
                server.used[slot] = false;
                close(fd);
            }
        }
        else close(fd);
        pthread_mutex_unlock(&server.lock);
    }
    return NULL;
}

int winos_vk_start(const char* socket_path, const char* vulkan_library, const char* cache_dir, const WinosVkOptions* options, const WinosVkHost* host) {
    if (server.listenFd >= 0 || !socket_path || !host || !host->window_size || !host->present) return -1;
    struct sockaddr_un address = {0};
    address.sun_family = AF_UNIX;
    if (strlen(socket_path) >= sizeof(address.sun_path)) return -1;
    strcpy(address.sun_path, socket_path);

    static void* libvulkan = NULL;
    if (!libvulkan) {
        libvulkan = openLibrary(vulkan_library);
        if (!libvulkan) return -1;
        initVulkanWrapper(&vulkanWrapper, libvulkan);
    }

    snprintf(wvk_cache_dir, sizeof(wvk_cache_dir), "%s", cache_dir ? cache_dir : "/tmp");
    server.host = *host;
    server.options = options ? *options : (WinosVkOptions){0};

    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (fd < 0) return -1;
    unlink(socket_path);
    if (bind(fd, (struct sockaddr*)&address, sizeof(address)) != 0 || chmod(socket_path, 0600) != 0 || listen(fd, 4) != 0 ||
        pthread_create(&server.acceptThread, NULL, acceptThread, (void*)(intptr_t)fd) != 0) {
        close(fd);
        return -1;
    }
    strcpy(server.path, socket_path);
    server.listenFd = fd;
    return 0;
}

void winos_vk_stop(void) {
    if (server.listenFd < 0) return;
    shutdown(server.listenFd, SHUT_RDWR);
    pthread_join(server.acceptThread, NULL);
    close(server.listenFd);
    server.listenFd = -1;
    unlink(server.path);
    pthread_mutex_lock(&server.lock);
    reap(true);
    pthread_mutex_unlock(&server.lock);
}

#define LOAD(name) PFN_##name name = (PFN_##name)gipa(instance, #name)

int winos_vk_probe(const char* vulkan_library, char* out, size_t len) {
    if (!out || !len) return -1;
    out[0] = 0;
    void* lib = openLibrary(vulkan_library);
    if (!lib) { snprintf(out, len, "error=no Vulkan loader\n"); return -1; }
    PFN_vkGetInstanceProcAddr gipa = (PFN_vkGetInstanceProcAddr)dlsym(lib, "vkGetInstanceProcAddr");
    PFN_vkCreateInstance create = gipa ? (PFN_vkCreateInstance)gipa(NULL, "vkCreateInstance") : NULL;
    int result = -1;
    VkInstance instance = VK_NULL_HANDLE;
    VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_1};
    VkInstanceCreateInfo info = {.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app};
    if (!create || create(&info, NULL, &instance) != VK_SUCCESS) {
        snprintf(out, len, "error=no Vulkan 1.1 instance\n");
        goto done;
    }
    LOAD(vkDestroyInstance);
    LOAD(vkEnumeratePhysicalDevices);
    LOAD(vkGetPhysicalDeviceProperties2);
    LOAD(vkGetPhysicalDeviceFeatures);
    LOAD(vkGetPhysicalDeviceFeatures2);
    LOAD(vkEnumerateDeviceExtensionProperties);

    uint32_t count = 1;
    VkPhysicalDevice device = VK_NULL_HANDLE;
    vkEnumeratePhysicalDevices(instance, &count, &device);
    if (count && device) {
        VkPhysicalDeviceDriverProperties driver = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DRIVER_PROPERTIES};
        VkPhysicalDeviceProperties2 props = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2, .pNext = &driver};
        vkGetPhysicalDeviceProperties2(device, &props);
        VkPhysicalDeviceFeatures f;
        vkGetPhysicalDeviceFeatures(device, &f);
        uint32_t v = props.properties.apiVersion;
        size_t at = snprintf(out, len,
            "name=%s\ntype=%d\nvendor=0x%04x\napi=%u.%u.%u\ndriver_id=%d\ndriver=%s %s\n"
            "bc=%d\ngeometry=%d\ntessellation=%d\nclip_distance=%d\ndual_source_blend=%d\nextensions=",
            props.properties.deviceName, props.properties.deviceType, props.properties.vendorID,
            VK_VERSION_MAJOR(v), VK_VERSION_MINOR(v), VK_VERSION_PATCH(v), driver.driverID, driver.driverName, driver.driverInfo,
            f.textureCompressionBC, f.geometryShader, f.tessellationShader, f.shaderClipDistance, f.dualSrcBlend);
        uint32_t n = 0;
        vkEnumerateDeviceExtensionProperties(device, NULL, &n, NULL);
        VkExtensionProperties* ext = calloc(n ? n : 1, sizeof(*ext));
        vkEnumerateDeviceExtensionProperties(device, NULL, &n, ext);
        int robustness = 0, timeline = v >= VK_API_VERSION_1_2;
        for (uint32_t i = 0; i < n && at < len; i++) {
            if (!strcmp(ext[i].extensionName, "VK_EXT_robustness2")) robustness = 1;
            if (!strcmp(ext[i].extensionName, "VK_KHR_timeline_semaphore")) timeline = 1;
            at += snprintf(out + at, len - at, "%s ", ext[i].extensionName);
        }
        /* What Mesa's Zink (OpenGL over Vulkan) refuses to start without. */
        VkPhysicalDeviceRobustness2FeaturesEXT robust = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ROBUSTNESS_2_FEATURES_EXT};
        VkPhysicalDeviceFeatures2 features = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, .pNext = &robust};
        if (robustness && vkGetPhysicalDeviceFeatures2) vkGetPhysicalDeviceFeatures2(device, &features);
        if (at < len) snprintf(out + at, len - at, "\nzink=%d\n", robust.nullDescriptor && timeline);
        free(ext);
        result = 0;
    }
    else snprintf(out, len, "error=no Vulkan device\n");
    vkDestroyInstance(instance, NULL);
done:
    dlclose(lib);
    return result;
}
