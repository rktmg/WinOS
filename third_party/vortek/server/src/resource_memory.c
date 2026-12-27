#include "resource_memory.h"
#include "sysvshared_memory.h"
#include "vulkan_helper.h"
#include "dma_utils.h"

#ifdef __ANDROID__
#include <dlfcn.h>
/* The buffer's file descriptor is only reachable through libnativewindow's handle accessor. */
typedef struct NativeHandle { int version, numFds, numInts, data[]; } NativeHandle;
static int AHardwareBuffer_getFd(AHardwareBuffer* hardwareBuffer) {
    static const NativeHandle* (*getNativeHandle)(const AHardwareBuffer*);
    if (!getNativeHandle) {
        void* lib = dlopen("libnativewindow.so", RTLD_NOW);
        if (lib) getNativeHandle = dlsym(lib, "AHardwareBuffer_getNativeHandle");
    }
    const NativeHandle* handle = getNativeHandle ? getNativeHandle(hardwareBuffer) : NULL;
    return handle && handle->numFds > 0 ? handle->data[0] : -1;
}
#endif
extern DeviceMemoryInfo deviceMemoryInfo;

static ResourceMemory* internalAllocate() {
    ResourceMemory* resourceMemory = calloc(1, sizeof(ResourceMemory));
    resourceMemory->buffer = VK_NULL_HANDLE;
    resourceMemory->memory = VK_NULL_HANDLE;
    resourceMemory->fd = -1;
    return resourceMemory;
}

#ifdef __ANDROID__
static AHardwareBuffer* allocateHardwareBuffer(int size) {
    AHardwareBuffer_Desc buffDesc = {0};
    buffDesc.width = size;
    buffDesc.height = 1;
    buffDesc.layers = 1;
    buffDesc.usage = AHARDWAREBUFFER_USAGE_CPU_WRITE_OFTEN | AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN;
    buffDesc.format = AHARDWAREBUFFER_FORMAT_BLOB;

    AHardwareBuffer* hardwareBuffer = NULL;
    AHardwareBuffer_allocate(&buffDesc, &hardwareBuffer);

    return hardwareBuffer;
}
#endif

/* WinOS: an opaque fd is not promised to be mappable, so check that mapping it shows the same bytes. */
static bool fdSharesMemory(VkDevice device, VkDeviceMemory memory, int fd) {
    const uint32_t magic = 0x574f5621u;
    uint32_t* mapped = NULL;
    if (vulkanWrapper.vkMapMemory(device, memory, 0, VK_WHOLE_SIZE, 0, (void**)&mapped) != VK_SUCCESS) return false;
    *mapped = magic;
    VkMappedMemoryRange range = {.sType = VK_STRUCTURE_TYPE_MAPPED_MEMORY_RANGE, .memory = memory, .size = VK_WHOLE_SIZE};
    vulkanWrapper.vkFlushMappedMemoryRanges(device, 1, &range);
    uint32_t* view = mmap(NULL, sizeof(magic), PROT_READ, MAP_SHARED, fd, 0);
    bool same = view != MAP_FAILED && *view == magic;
    if (view != MAP_FAILED) munmap(view, sizeof(magic));
    vulkanWrapper.vkUnmapMemory(device, memory);
    return same;
}

/* WinOS: last resort, shared pages that the driver imports (VK_EXT_external_memory_host). */
static bool importHostMemory(VkDevice device, VkMemoryAllocateInfo* memoryInfo, ResourceMemory* resourceMemory) {
    size_t page = getpagesize();
    size_t size = (memoryInfo->allocationSize + page - 1) / page * page;
    int fd = ashmemCreateRegion("vt-host-memory", size);
    if (fd < 0) return false;
    void* pages = mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (pages == MAP_FAILED) {
        close(fd);
        return false;
    }
    VkImportMemoryHostPointerInfoEXT import = {.sType = VK_STRUCTURE_TYPE_IMPORT_MEMORY_HOST_POINTER_INFO_EXT,
                                               .handleType = VK_EXTERNAL_MEMORY_HANDLE_TYPE_HOST_ALLOCATION_BIT_EXT,
                                               .pHostPointer = pages};
    VkMemoryAllocateInfo info = *memoryInfo;
    info.pNext = &import;
    info.allocationSize = size;
    if (vulkanWrapper.vkAllocateMemory(device, &info, NULL, &resourceMemory->memory) != VK_SUCCESS) {
        resourceMemory->memory = VK_NULL_HANDLE;
        munmap(pages, size);
        close(fd);
        return false;
    }
    resourceMemory->hostMapping = pages;
    resourceMemory->hostSize = size;
    resourceMemory->fd = fd;
    memoryInfo->allocationSize = size;
    return true;
}

ResourceMemory* ResourceMemory_allocate(VkContext* context, VkDevice device, VkMemoryAllocateInfo* memoryInfo) {
    uint64_t maxAllocationSize = (VkDeviceSize)context->maxDeviceMemory << 20;
    if (maxAllocationSize == 0) maxAllocationSize = deviceMemoryInfo.maxAllocationSize;
    if ((context->totalAllocationSize + memoryInfo->allocationSize) >= maxAllocationSize) return NULL;

    VkResult result;
    ResourceMemory* resourceMemory = internalAllocate();
    if (isHostVisibleMemory(memoryInfo->memoryTypeIndex)) {
        bool hasExternalMemoryFd = context->hasExternalMemoryFd;
        bool hasExternalMemoryDMABuf = context->hasExternalMemoryDMABuf;

        switch (context->resourceMemoryType) {
            case RESOURCE_MEMORY_TYPE_OPAQUE_FD:
                hasExternalMemoryFd = true;
                hasExternalMemoryDMABuf = false;
                break;
            case RESOURCE_MEMORY_TYPE_DMA_BUF:
                hasExternalMemoryFd = false;
                hasExternalMemoryDMABuf = true;
                break;
            case RESOURCE_MEMORY_TYPE_AHARDWAREBUFFER:
                hasExternalMemoryFd = false;
                hasExternalMemoryDMABuf = false;
                break;
        }

        /* WinOS: try each way of sharing the pages with the guest until one works. */
        VkDeviceSize wanted = memoryInfo->allocationSize;
        const void* callerNext = memoryInfo->pNext;
        if (hasExternalMemoryFd) {
            VkExternalMemoryBufferCreateInfo externalMemoryBufferInfo = {0};
            externalMemoryBufferInfo.sType = VK_STRUCTURE_TYPE_EXTERNAL_MEMORY_BUFFER_CREATE_INFO;
            externalMemoryBufferInfo.handleTypes = VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT;

            VkBufferCreateInfo bufferInfo = {0};
            bufferInfo.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO;
            bufferInfo.pNext = &externalMemoryBufferInfo;
            bufferInfo.size = memoryInfo->allocationSize;
            bufferInfo.usage = VK_BUFFER_USAGE_TRANSFER_SRC_BIT |
                               VK_BUFFER_USAGE_TRANSFER_DST_BIT |
                               VK_BUFFER_USAGE_UNIFORM_TEXEL_BUFFER_BIT |
                               VK_BUFFER_USAGE_STORAGE_TEXEL_BUFFER_BIT |
                               VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT |
                               VK_BUFFER_USAGE_STORAGE_BUFFER_BIT |
                               VK_BUFFER_USAGE_INDEX_BUFFER_BIT |
                               VK_BUFFER_USAGE_VERTEX_BUFFER_BIT |
                               VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT;
            bufferInfo.sharingMode = VK_SHARING_MODE_EXCLUSIVE;

            result = vulkanWrapper.vkCreateBuffer(device, &bufferInfo, NULL, &resourceMemory->buffer);
            if (result != VK_SUCCESS) goto noOpaqueFd;

            VkMemoryRequirements memReqs = {0};
            vulkanWrapper.vkGetBufferMemoryRequirements(device, resourceMemory->buffer, &memReqs);

            VkExportMemoryAllocateInfo exportMemoryInfo = {0};
            exportMemoryInfo.sType = VK_STRUCTURE_TYPE_EXPORT_MEMORY_ALLOCATE_INFO;
            exportMemoryInfo.handleTypes = VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT;

            VkMemoryDedicatedAllocateInfo memoryDedicatedInfo = {0};
            memoryDedicatedInfo.sType = VK_STRUCTURE_TYPE_MEMORY_DEDICATED_ALLOCATE_INFO;
            memoryDedicatedInfo.pNext = &exportMemoryInfo;
            memoryDedicatedInfo.image = VK_NULL_HANDLE;
            memoryDedicatedInfo.buffer = resourceMemory->buffer;

            memoryInfo->pNext = &memoryDedicatedInfo;
            memoryInfo->allocationSize = memReqs.size;
            result = vulkanWrapper.vkAllocateMemory(device, memoryInfo, NULL, &resourceMemory->memory);
            if (result != VK_SUCCESS) goto noOpaqueFd;

            VkMemoryGetFdInfoKHR getFdInfo = {0};
            getFdInfo.sType = VK_STRUCTURE_TYPE_MEMORY_GET_FD_INFO_KHR;
            getFdInfo.memory = resourceMemory->memory;
            getFdInfo.handleType = VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT;

            int fd = -1;
            result = vulkanWrapper.vkGetMemoryFd(device, &getFdInfo, &fd);
            if (result != VK_SUCCESS || fd <= 0) goto noOpaqueFd;
            if (!fdSharesMemory(device, resourceMemory->memory, fd)) {
                close(fd);
                goto noOpaqueFd;
            }
            resourceMemory->fd = fd;
            goto shared;
        }
noOpaqueFd:
        if (resourceMemory->memory) {
            vulkanWrapper.vkFreeMemory(device, resourceMemory->memory, NULL);
            resourceMemory->memory = VK_NULL_HANDLE;
        }
        if (resourceMemory->buffer) {
            vulkanWrapper.vkDestroyBuffer(device, resourceMemory->buffer, NULL);
            resourceMemory->buffer = VK_NULL_HANDLE;
        }
        memoryInfo->allocationSize = wanted;
        memoryInfo->pNext = callerNext;
        {
            if ((getMemoryPropertyFlags(memoryInfo->memoryTypeIndex) & VK_MEMORY_PROPERTY_HOST_CACHED_BIT)) {
                memoryInfo->memoryTypeIndex = getMemoryTypeIndex(0x7FFFFFFF, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);
            }

            bool useExternalMemoryAHB = !hasExternalMemoryDMABuf;
            if (hasExternalMemoryDMABuf) {
                int fd = dmabuf_alloc(memoryInfo->allocationSize);
                if (fd > 0) {
                    int dupFd = dup(fd);
                    VkImportMemoryFdInfoKHR memoryImportInfo = {0};
                    memoryImportInfo.sType = VK_STRUCTURE_TYPE_IMPORT_MEMORY_FD_INFO_KHR;
                    memoryImportInfo.fd = dupFd;
                    memoryImportInfo.handleType = VK_EXTERNAL_MEMORY_HANDLE_TYPE_DMA_BUF_BIT_EXT;

                    memoryInfo->pNext = &memoryImportInfo;
                    result = vulkanWrapper.vkAllocateMemory(device, memoryInfo, NULL, &resourceMemory->memory);
                    if (result == VK_SUCCESS) {
                        resourceMemory->fd = fd;
                    }
                    else {
                        CLOSEFD(fd);
                        CLOSEFD(dupFd);
                        useExternalMemoryAHB = true;
                    }
                }
                else useExternalMemoryAHB = true;
            }

#ifdef __ANDROID__
            if (useExternalMemoryAHB) {
                AHardwareBuffer* hardwareBuffer = allocateHardwareBuffer(memoryInfo->allocationSize);
                if (!hardwareBuffer) goto noHardwareBuffer;
                resourceMemory->hardwareBuffer = hardwareBuffer;

                int fd = AHardwareBuffer_getFd(hardwareBuffer);
                if (fd <= 0) goto noHardwareBuffer;

                VkImportAndroidHardwareBufferInfoANDROID memoryImportInfo = {0};
                memoryImportInfo.sType = VK_STRUCTURE_TYPE_IMPORT_ANDROID_HARDWARE_BUFFER_INFO_ANDROID;
                memoryImportInfo.buffer = hardwareBuffer;

                memoryInfo->pNext = &memoryImportInfo;
                result = vulkanWrapper.vkAllocateMemory(device, memoryInfo, NULL, &resourceMemory->memory);
                if (result != VK_SUCCESS) goto noHardwareBuffer;
                resourceMemory->fd = dup(fd);
            }
noHardwareBuffer:;
#endif
            if (resourceMemory->fd == -1) {
                memoryInfo->pNext = callerNext;
                if (!importHostMemory(device, memoryInfo, resourceMemory)) goto error;
            }
            result = VK_SUCCESS;
        }
shared:;
    }
    else {
        result = vulkanWrapper.vkAllocateMemory(device, memoryInfo, NULL, &resourceMemory->memory);
        if (result != VK_SUCCESS) goto error;
    }

    if (result == VK_SUCCESS) context->totalAllocationSize += memoryInfo->allocationSize;
    resourceMemory->allocationSize = memoryInfo->allocationSize;
    return resourceMemory;

error:
    ResourceMemory_free(context, device, resourceMemory);
    return NULL;
}

void ResourceMemory_free(VkContext* context, VkDevice device, ResourceMemory* resourceMemory) {
    if (!resourceMemory) return;

    if (resourceMemory->buffer) {
        vulkanWrapper.vkDestroyBuffer(device, resourceMemory->buffer, NULL);
        resourceMemory->buffer = VK_NULL_HANDLE;
    }

    CLOSEFD(resourceMemory->fd);
    if (resourceMemory->memory) {
        vulkanWrapper.vkFreeMemory(device, resourceMemory->memory, NULL);
        resourceMemory->memory = VK_NULL_HANDLE;

        uint64_t totalAllocationSize = context->totalAllocationSize;
        totalAllocationSize = totalAllocationSize > resourceMemory->allocationSize ? (totalAllocationSize - resourceMemory->allocationSize) : 0;
        context->totalAllocationSize = totalAllocationSize;
    }

    if (resourceMemory->hostMapping) {
        munmap(resourceMemory->hostMapping, resourceMemory->hostSize);
        resourceMemory->hostMapping = NULL;
    }

#ifdef __ANDROID__
    if (resourceMemory->hardwareBuffer) {
        AHardwareBuffer_release(resourceMemory->hardwareBuffer);
        resourceMemory->hardwareBuffer = NULL;
    }
#endif

    resourceMemory->allocationSize = 0;
    MEMFREE(resourceMemory);
}