/* The part of Android's public AHardwareBuffer interface (API 26) the bridge uses, so it builds without the NDK. */
#pragma once
#include <stdint.h>
typedef struct AHardwareBuffer AHardwareBuffer;
typedef struct AHardwareBuffer_Desc {
    uint32_t width, height, layers, format;
    uint64_t usage;
    uint32_t stride, rfu0;
    uint64_t rfu1;
} AHardwareBuffer_Desc;
enum { AHARDWAREBUFFER_FORMAT_BLOB = 0x21 };
enum { AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN = 3, AHARDWAREBUFFER_USAGE_CPU_WRITE_OFTEN = 3 << 4 };
int AHardwareBuffer_allocate(const AHardwareBuffer_Desc* desc, AHardwareBuffer** buffer);
void AHardwareBuffer_release(AHardwareBuffer* buffer);
