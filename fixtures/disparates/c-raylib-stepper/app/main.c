/* VAT-B03: a clamped stepper. `step` branches and uses a local, so it has
 * no D1 form: Vatican emits it as scoped C only (`pure: absent`). The two
 * buttons pass constants, which become constants in each unit. */
#include <raylib.h>
#include <raygui.h>

static int level = 5;

static void step(int by)
{
    int next = level + by * 2;
    if (next > 10)
        next = 10;
    else if (next < 0)
        next = 0;
    level = next;
}

int main(void)
{
    InitWindow(200, 100, "Level");
    while (!WindowShouldClose()) {
        BeginDrawing();
        if (GuiButton((Rectangle){ 10, 10, 80, 30 }, "Down"))
            step(-1);
        if (GuiButton((Rectangle){ 110, 10, 80, 30 }, "Up"))
            step(1);
        DrawText(TextFormat("%d", level), 10, 60, 20, DARKGRAY);
        EndDrawing();
    }
    CloseWindow();
    return 0;
}
