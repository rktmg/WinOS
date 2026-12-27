#ifndef WINOS_SHARED_MEMORY_H
#define WINOS_SHARED_MEMORY_H
#include <stdint.h>
extern int ashmemCreateRegion(const char* name, int64_t size);
#endif
