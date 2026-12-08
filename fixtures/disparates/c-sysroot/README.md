# c-sysroot

Declaration-only stand-ins for raylib 5.0 (`raylib.h`) and raygui 4.0
(`raygui.h`), used by the Disparates C fixtures. They hold only the
declarations, types and colour constants the fixtures use, with the
upstream signatures and values. Upstream is zlib-licensed; no
implementation is included.

This directory is not project source. Fixtures pass it with
`-isystem ../../c-sysroot`, so its declarations count as framework headers.
