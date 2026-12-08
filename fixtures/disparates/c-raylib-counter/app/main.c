/* DEL-B01's counter, written as a raylib + raygui C program.
 * Paired with crates/sash/fixtures/interactive-live.gscene. */
#include <raylib.h>
#include <raygui.h>

#define WINDOW_W 320
#define WINDOW_H 160

static int count = 0;

static void add(int amount)
{
    count = count + amount;
}

int main(void)
{
    int amount = 1;
    bool editing = false;

    InitWindow(WINDOW_W, WINDOW_H, "Count");
    SetTargetFPS(60);
    while (!WindowShouldClose()) {
        BeginDrawing();
        ClearBackground(RAYWHITE);
        if (GuiValueBox((Rectangle){ 20, 60, 120, 30 }, "Amount", &amount, -1000000, 1000000, editing))
            editing = !editing;
        if (GuiButton((Rectangle){ 160, 60, 80, 30 }, "Add"))
            add(amount);
        DrawText(TextFormat("%d", count), 20, 110, 20, DARKGRAY);
        EndDrawing();
    }
    CloseWindow();
    return 0;
}
