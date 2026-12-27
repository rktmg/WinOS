/* The one liblog declaration the bridge uses, so it builds without the NDK. */
#pragma once
#define ANDROID_LOG_DEBUG 3
int __android_log_print(int priority, const char* tag, const char* format, ...) __attribute__((format(printf, 3, 4)));
