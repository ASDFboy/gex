`libpostcard.so` is compiled from `activity.c` for `aarch64-linux-android24`.
It exports a no-op NativeActivity entry point for packaging tests, not a UI.
Compile with Clang, then link with `rust-lld -flavor gnu -shared -m
aarch64linux -z max-page-size=16384 -soname libpostcard.so`.
