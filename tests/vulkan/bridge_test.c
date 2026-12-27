/* End-to-end test of the Vulkan bridge: guest driver -> socket -> server -> this computer's Vulkan -> present callback.
   Run by tests/vulkan/run.sh. It proves the protocol and presentation, not the speed or features of any phone GPU. */
#include <dlfcn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <X11/Xlib.h>
#define VK_USE_PLATFORM_XLIB_KHR
#include <vulkan/vulkan.h>
#include "winos_vk.h"

#define WINDOW 77u
#define W 64
#define H 48
static unsigned frames, pixel, frame_w, frame_h;
static void size_of(void* u, uint32_t id, int16_t out[2]) { if (id == WINDOW) { out[0] = W; out[1] = H; } }
static void present(void* u, uint32_t id, const void* p, uint32_t w, uint32_t h, int rgba) {
    const unsigned char* c = (const unsigned char*)p + (h / 2 * w + w / 2) * 4;
    frame_w = w; frame_h = h; frames++;
    pixel = rgba ? (c[0] << 16 | c[1] << 8 | c[2]) : (c[2] << 16 | c[1] << 8 | c[0]);
}
#define CHECK(x) do { if (!(x)) { fprintf(stderr, "FAILED line %d: %s\n", __LINE__, #x); exit(1); } } while (0)
#define OK(x) CHECK((x) == VK_SUCCESS)
#define F(name) PFN_##name name = (PFN_##name)gipa(instance, #name); CHECK(name)

int main(int argc, char** argv) {
    CHECK(argc == 3);
    void* server = dlopen(argv[1], RTLD_NOW | RTLD_LOCAL);
    if (!server) fprintf(stderr, "%s\n", dlerror());
    CHECK(server);
    int (*start)(const char*, const char*, const char*, const WinosVkOptions*, const WinosVkHost*) = dlsym(server, "winos_vk_start");
    void (*stop)(void) = dlsym(server, "winos_vk_stop");
    int (*probe)(const char*, char*, size_t) = dlsym(server, "winos_vk_probe");
    CHECK(start && stop && probe);
    static char text[16384];
    OK(probe(NULL, text, sizeof(text)));
    CHECK(strstr(text, "name=") && strstr(text, "type=") && strstr(text, "extensions="));
    printf("host %.*s\n", (int)strcspn(text, "\n"), text);

    char dir[] = "/tmp/wvkXXXXXX", path[64];
    CHECK(mkdtemp(dir));
    snprintf(path, sizeof(path), "%s/s", dir);
    WinosVkHost host = {.window_size = size_of, .present = present};
    OK(start(path, NULL, dir, NULL, &host));
    setenv("WINOS_VK_SOCKET", path, 1);

    void* icd = dlopen(argv[2], RTLD_NOW | RTLD_LOCAL);
    if (!icd) fprintf(stderr, "%s\n", dlerror());
    CHECK(icd);
    PFN_vkGetInstanceProcAddr gipa = (PFN_vkGetInstanceProcAddr)dlsym(icd, "vk_icdGetInstanceProcAddr");
    CHECK(gipa);
    VkInstance instance = VK_NULL_HANDLE;
    PFN_vkCreateInstance create = (PFN_vkCreateInstance)gipa(NULL, "vkCreateInstance");
    CHECK(create);
    const char* iext[] = {"VK_KHR_surface", "VK_KHR_xlib_surface"};
    VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_1};
    VkInstanceCreateInfo ii = {.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app, .enabledExtensionCount = 2, .ppEnabledExtensionNames = iext};
    OK(create(&ii, NULL, &instance));
    F(vkEnumeratePhysicalDevices); F(vkGetPhysicalDeviceProperties); F(vkCreateDevice); F(vkGetDeviceQueue);
    F(vkCreateXlibSurfaceKHR); F(vkCreateSwapchainKHR); F(vkGetSwapchainImagesKHR); F(vkAcquireNextImageKHR); F(vkQueuePresentKHR);
    F(vkCreateCommandPool); F(vkAllocateCommandBuffers); F(vkBeginCommandBuffer); F(vkCmdPipelineBarrier); F(vkCmdClearColorImage);
    F(vkEndCommandBuffer); F(vkQueueSubmit); F(vkQueueWaitIdle); F(vkDestroySwapchainKHR); F(vkDestroyDevice); F(vkDestroyInstance);
    F(vkCreateFence); F(vkWaitForFences); F(vkResetFences); F(vkCreateBuffer); F(vkGetBufferMemoryRequirements); F(vkAllocateMemory);
    F(vkBindBufferMemory); F(vkMapMemory); F(vkUnmapMemory); F(vkCmdFillBuffer); F(vkGetPhysicalDeviceMemoryProperties);

    uint32_t n = 1;
    VkPhysicalDevice gpu;
    VkResult r = vkEnumeratePhysicalDevices(instance, &n, &gpu);
    CHECK((r == VK_SUCCESS || r == VK_INCOMPLETE) && n == 1);
    VkPhysicalDeviceProperties p;
    vkGetPhysicalDeviceProperties(gpu, &p);
    printf("guest device: %s, type %d, api %u.%u\n", p.deviceName, p.deviceType, VK_VERSION_MAJOR(p.apiVersion), VK_VERSION_MINOR(p.apiVersion));
    CHECK(strncmp(p.deviceName, "Vortek (", 8) == 0);

    float priority = 1;
    VkDeviceQueueCreateInfo qi = {.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueCount = 1, .pQueuePriorities = &priority};
    const char* dext[] = {"VK_KHR_swapchain"};
    VkDeviceCreateInfo di = {.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .queueCreateInfoCount = 1, .pQueueCreateInfos = &qi, .enabledExtensionCount = 1, .ppEnabledExtensionNames = dext};
    VkDevice device;
    OK(vkCreateDevice(gpu, &di, NULL, &device));
    VkQueue queue;
    vkGetDeviceQueue(device, 0, 0, &queue);

    VkCommandPoolCreateInfo pi = {.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, .flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT};
    VkCommandPool pool;
    OK(vkCreateCommandPool(device, &pi, NULL, &pool));
    VkCommandBufferAllocateInfo ai = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pool, .commandBufferCount = 1};
    VkCommandBuffer cmd;
    OK(vkAllocateCommandBuffers(device, &ai, &cmd));
    VkFenceCreateInfo fi = {.sType = VK_STRUCTURE_TYPE_FENCE_CREATE_INFO};
    VkFence fence;
    OK(vkCreateFence(device, &fi, NULL, &fence));
    VkCommandBufferBeginInfo bi = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
    VkSubmitInfo si = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cmd};

    /* Memory the CPU can map: the GPU writes it, the guest reads it. */
    VkBufferCreateInfo buffer_info = {.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = 4096, .usage = VK_BUFFER_USAGE_TRANSFER_DST_BIT};
    VkBuffer buffer;
    OK(vkCreateBuffer(device, &buffer_info, NULL, &buffer));
    VkMemoryRequirements need;
    vkGetBufferMemoryRequirements(device, buffer, &need);
    VkPhysicalDeviceMemoryProperties mem;
    vkGetPhysicalDeviceMemoryProperties(gpu, &mem);
    uint32_t type = 0;
    while (type < mem.memoryTypeCount && !((need.memoryTypeBits >> type & 1) && (mem.memoryTypes[type].propertyFlags & 6) == 6)) type++;
    CHECK(type < mem.memoryTypeCount);
    VkMemoryAllocateInfo mi = {.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = need.size, .memoryTypeIndex = type};
    VkDeviceMemory memory;
    OK(vkAllocateMemory(device, &mi, NULL, &memory));
    OK(vkBindBufferMemory(device, buffer, memory, 0));
    uint32_t* mapped;
    OK(vkMapMemory(device, memory, 0, VK_WHOLE_SIZE, 0, (void**)&mapped));
    OK(vkBeginCommandBuffer(cmd, &bi));
    vkCmdFillBuffer(cmd, buffer, 0, 4096, 0xc0ffee42u);
    OK(vkEndCommandBuffer(cmd));
    OK(vkQueueSubmit(queue, 1, &si, fence));
    OK(vkWaitForFences(device, 1, &fence, VK_TRUE, 5000000000ull));
    CHECK(mapped[0] == 0xc0ffee42u && mapped[1023] == 0xc0ffee42u);
    printf("mapped memory: ok\n");

    VkXlibSurfaceCreateInfoKHR xi = {.sType = VK_STRUCTURE_TYPE_XLIB_SURFACE_CREATE_INFO_KHR, .window = WINDOW};
    VkSurfaceKHR surface;
    OK(vkCreateXlibSurfaceKHR(instance, &xi, NULL, &surface));
    VkSwapchainCreateInfoKHR sc = {.sType = VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR, .surface = surface, .minImageCount = 3,
        .imageFormat = VK_FORMAT_B8G8R8A8_UNORM, .imageExtent = {W, H}, .imageArrayLayers = 1,
        .imageUsage = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT, .presentMode = VK_PRESENT_MODE_FIFO_KHR, .clipped = 1};
    VkSwapchainKHR chain;
    OK(vkCreateSwapchainKHR(device, &sc, NULL, &chain));
    uint32_t count = 8;
    VkImage images[8];
    OK(vkGetSwapchainImagesKHR(device, chain, &count, images));

    const float colours[2][4] = {{1, 0.5f, 0, 1}, {0, 0.25f, 1, 1}};
    const unsigned wanted[2] = {0xff8000, 0x0040ff};
    for (int frame = 0; frame < 30; frame++) {
        uint32_t index;
        OK(vkResetFences(device, 1, &fence));
        r = vkAcquireNextImageKHR(device, chain, 5000000000ull, VK_NULL_HANDLE, fence, &index);
        CHECK(r == VK_SUCCESS || r == VK_SUBOPTIMAL_KHR);
        OK(vkWaitForFences(device, 1, &fence, VK_TRUE, 5000000000ull));
        OK(vkResetFences(device, 1, &fence));
        OK(vkBeginCommandBuffer(cmd, &bi));
        VkImageMemoryBarrier b = {.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER, .image = images[index], .newLayout = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
            .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED, .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED, .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1}};
        vkCmdPipelineBarrier(cmd, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT, 0, 0, NULL, 0, NULL, 1, &b);
        vkCmdClearColorImage(cmd, images[index], VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, (const VkClearColorValue*)colours[frame & 1], 1, &b.subresourceRange);
        b.oldLayout = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL;
        b.newLayout = VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL; /* what the server copies from */
        vkCmdPipelineBarrier(cmd, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT, 0, 0, NULL, 0, NULL, 1, &b);
        OK(vkEndCommandBuffer(cmd));
        OK(vkQueueSubmit(queue, 1, &si, VK_NULL_HANDLE));
        OK(vkQueueWaitIdle(queue));
        VkPresentInfoKHR pr = {.sType = VK_STRUCTURE_TYPE_PRESENT_INFO_KHR, .swapchainCount = 1, .pSwapchains = &chain, .pImageIndices = &index};
        r = vkQueuePresentKHR(queue, &pr);
        CHECK(r == VK_SUCCESS || r == VK_SUBOPTIMAL_KHR);
        OK(vkQueueWaitIdle(queue)); /* a round trip, so the present has been handled */
        CHECK(frames == (unsigned)frame + 1 && frame_w == W && frame_h == H);
        unsigned got = pixel, want = wanted[frame & 1];
        for (int s = 0; s < 24; s += 8) CHECK(abs((int)(got >> s & 255) - (int)(want >> s & 255)) <= 1);
    }
    printf("presented %u frames with the expected colours\n", frames);
    vkDestroySwapchainKHR(device, chain, NULL);
    vkDestroyDevice(device, NULL);
    vkDestroyInstance(instance, NULL);
    stop();
    printf("bridge test: ok\n");
    return 0;
}
