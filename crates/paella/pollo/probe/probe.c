/* Paella toolchain probe: the smallest program that exercises compile,
 * link, executable conversion and packaging. Never published. */
#include <stdio.h>
#include <orbis/libkernel.h>

int main(void) {
    printf("PAELLA-PROBE ok\n");
    for (;;) sceKernelUsleep(1000000);
    return 0;
}
