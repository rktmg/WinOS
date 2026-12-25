/* Minimal unwinder for panic=abort builds without the Android NDK.
 * Rust's std only needs these symbols to print a backtrace; with panic=abort
 * no frame is ever unwound. Every walk reports "end of stack". */
typedef struct _Ctx Ctx;
typedef int (*TraceFn)(Ctx *, void *);
int _Unwind_Backtrace(TraceFn fn, void *arg) { (void)fn; (void)arg; return 5; }
unsigned long _Unwind_GetIP(Ctx *c) { (void)c; return 0; }
unsigned long _Unwind_GetIPInfo(Ctx *c, int *before) { (void)c; if (before) *before = 0; return 0; }
unsigned long _Unwind_GetCFA(Ctx *c) { (void)c; return 0; }
unsigned long _Unwind_GetRegionStart(Ctx *c) { (void)c; return 0; }
unsigned long _Unwind_GetTextRelBase(Ctx *c) { (void)c; return 0; }
unsigned long _Unwind_GetDataRelBase(Ctx *c) { (void)c; return 0; }
void *_Unwind_GetLanguageSpecificData(Ctx *c) { (void)c; return 0; }
void *_Unwind_FindEnclosingFunction(void *pc) { (void)pc; return 0; }
void _Unwind_SetGR(Ctx *c, int r, unsigned long v) { (void)c; (void)r; (void)v; }
void _Unwind_SetIP(Ctx *c, unsigned long v) { (void)c; (void)v; }
int _Unwind_RaiseException(void *e) { (void)e; __builtin_trap(); }
void _Unwind_Resume(void *e) { (void)e; __builtin_trap(); }
void _Unwind_DeleteException(void *e) { (void)e; }
