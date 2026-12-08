/* The Vatican proposal's draw_button example (VATICAN-0 probe 1). */
#include <raylib.h>

void draw_button(int state)
{
    switch (state) {
        case 0:
            DrawRectangle(0, 0, 100, 40, BLUE);
            break;
        case 1:
            DrawRectangle(0, 0, 110, 44, GREEN);
            break;
        case 2:
            DrawRectangle(0, 0, 95, 38, RED);
            break;
    }
}
