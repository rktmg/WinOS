/* WinOS: anonymous shared memory through memfd (Linux 3.17+), which works on Android and desktop Linux alike. */
#include <stdint.h>
#include <sys/syscall.h>
#include <unistd.h>
#include "sysvshared_memory.h"

int ashmemCreateRegion(const char* name, int64_t size) {
    int fd = (int)syscall(__NR_memfd_create, name, 1u /* MFD_CLOEXEC */);
    if (fd < 0) return -1;
    if (ftruncate(fd, size) != 0) {
        close(fd);
        return -1;
    }
    return fd;
}
