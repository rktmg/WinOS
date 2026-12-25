# Plan

| Stage | State |
|---|---|
| 1 Audit | Done, except line-by-line reading of the three native renderers |
| 2 Architecture | Done |
| 3 Android foundation | Built, needs a phone |
| 4 Interface | Done |
| 5 Runtime | Done, checked in emulation |
| 6 Graphics, sound, input | 2D, sound bridge and input done. 3D on Adreno needs a phone. OpenGL and other GPUs open |
| 7 Installation and launching | Done, checked in emulation |
| 8 Advanced features | Registry, overrides, variables, drives, backup done. Online updates open |
| 9 Testing | Automated and emulated tests done. Phone tests open |
| 10 Release | Not ready: phone tests and license points open |

## Next, in this order

1. Phone test with the list in `TESTING.md`, fix what it finds.
2. GPU buffers for 3D frames instead of CPU copies.
3. Vulkan on other GPUs (a Vortek-compatible renderer), then OpenGL.
4. Wine Mono import with one tap.
5. Editable on-screen controls.
6. License points from `LICENSES.md`.
