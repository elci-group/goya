/* Paella native control program (PAELLA-001 P1A): an original minimal PS4
 * program, used as the known-good reference for the toolchain path. It is
 * not a Goya application. It shows no video; it writes a heartbeat to the
 * kernel log once a second. */
#include <stdio.h>
#include <orbis/libkernel.h>

int main(void) {
    unsigned beat = 0;
    printf("PAELLA-CONTROL start\n");
    for (;;) {
        printf("PAELLA-CONTROL heartbeat %u\n", beat++);
        sceKernelUsleep(1000000);
    }
    return 0;
}
