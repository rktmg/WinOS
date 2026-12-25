// Stands in for box64: installs Android's app system-call filter, then starts the real box64.
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <linux/audit.h>
#include <linux/filter.h>
#include <linux/seccomp.h>
#include <stddef.h>
#include <stdio.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/syscall.h>
#include <unistd.h>
static const int allowed[] = {
#include "allowed.h"
};
int main(int c, char **v) {
  int n = sizeof allowed / sizeof *allowed, k = 0;
  unsigned deny = access("/data/local/tmp/log-only", F_OK) == 0 ? SECCOMP_RET_LOG : SECCOMP_RET_KILL_PROCESS;
  struct sock_filter f[2 * 400 + 8];
  f[k++] = (struct sock_filter)BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, nr));
  for (int i = 0; i < n; i++) {
    f[k++] = (struct sock_filter)BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, allowed[i], 0, 1);
    f[k++] = (struct sock_filter)BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ALLOW);
  }
  f[k++] = (struct sock_filter)BPF_STMT(BPF_RET | BPF_K, deny);
  struct sock_fprog p = {k, f};
  // Wine starts further programs through this same file; one filter is enough.
  if (prctl(PR_GET_SECCOMP) != 2 && (prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) || prctl(PR_SET_SECCOMP, SECCOMP_MODE_FILTER, &p))) perror("seccomp");
  char real[512]; snprintf(real, sizeof real, "/data/data/com.winosapp/files/rootfs/usr/local/bin/box64.real");
  execv(real, v); perror(real); return 127;
}
