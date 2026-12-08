/* VAT-B04: a lamp. `draw_lamp` is a draw switch (its picture depends on
 * `mode` alone), so Vatican makes it a @graphic, and the call in the frame
 * loop becomes a cell that draws it from scene state. `cycle` branches, so
 * its logic is scoped C only. */
#include <raylib.h>
#include <raygui.h>

static int mode = 0;

static void draw_lamp(int m)
{
    switch (m) {
    case 0:
        DrawRectangle(10, 10, 80, 80, DARKGRAY);
        break;
    case 1:
    case 2:
        DrawRectangle(10, 10, 80, 80, GREEN);
        DrawRectangle(30, 30, 40, 40, RAYWHITE);
        break;
    default:
        DrawRectangle(10, 10, 80, 80, RED);
    }
}

static void cycle(void)
{
    if (mode >= 2)
        mode = 0;
    else
        mode = mode + 1;
}

int main(void)
{
    InitWindow(200, 160, "Lamp");
    while (!WindowShouldClose()) {
        BeginDrawing();
        ClearBackground(RAYWHITE);
        draw_lamp(mode);
        if (GuiButton((Rectangle){ 110, 40, 80, 30 }, "Cycle"))
            cycle();
        EndDrawing();
    }
    CloseWindow();
    return 0;
}
