// System calls that Android 16 allows for apps (allowed.txt) come from the lists in bionic, tag android-16.0.0_r1.
// Stands in for box64: installs Android's app system-call filter, then starts the real box64.
// Uses no C library, because a normal one makes calls that the inherited filter forbids.
#include <asm/unistd.h>
#include <linux/filter.h>
#include <linux/seccomp.h>
static long sc(long n, long a, long b, long c, long d, long e) {
  register long x8 asm("x8") = n, x0 asm("x0") = a, x1 asm("x1") = b, x2 asm("x2") = c, x3 asm("x3") = d, x4 asm("x4") = e;
  asm volatile("svc 0" : "+r"(x0) : "r"(x8), "r"(x1), "r"(x2), "r"(x3), "r"(x4) : "memory", "cc");
  return x0;
}
static const int allowed[] = {
#include "allowed.h"
};
static struct sock_filter f[2 * 400 + 8];
void start_c(long *sp) {
  long argc = sp[0]; char **argv = (char **)(sp + 1), **envp = argv + argc + 1;
  if (sc(__NR_prctl, 21 /* PR_GET_SECCOMP */, 0, 0, 0, 0) != 2) {
    int n = sizeof allowed / sizeof *allowed, k = 0;
    f[k++] = (struct sock_filter)BPF_STMT(BPF_LD | BPF_W | BPF_ABS, 0);
    for (int i = 0; i < n; i++) {
      f[k++] = (struct sock_filter)BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, allowed[i], 0, 1);
      f[k++] = (struct sock_filter)BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ALLOW);
    }
    f[k++] = (struct sock_filter)BPF_STMT(BPF_RET | BPF_K, DENY);
    struct sock_fprog p = {k, f};
    sc(__NR_prctl, 38 /* PR_SET_NO_NEW_PRIVS */, 1, 0, 0, 0);
    if (sc(__NR_prctl, 22 /* PR_SET_SECCOMP */, 2, (long)&p, 0, 0)) sc(__NR_exit_group, 125, 0, 0, 0, 0);
  }
  sc(__NR_execve, (long)"/data/data/com.winosapp/files/rootfs/usr/local/bin/box64.real", (long)argv, (long)envp, 0, 0);
  sc(__NR_exit_group, 127, 0, 0, 0, 0);
}
asm(".globl _start\n_start: mov x0, sp\n bl start_c\n");
