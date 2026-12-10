# Dipakai jpegli-sys (CMake) lewat .cargo/config.toml. Tanpa ini CMake memilih
# runtime C++ dinamis dan mengabaikan +crt-static, sehingga exe butuh msvcp140.dll.
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded" CACHE STRING "" FORCE)

# Dengan berkas toolchain, crate `cmake` tidak lagi menyebut compilernya; tanpa
# ini Ninja bisa memilih GCC yang kebetulan ada di PATH.
set(CMAKE_C_COMPILER cl)
set(CMAKE_CXX_COMPILER cl)
