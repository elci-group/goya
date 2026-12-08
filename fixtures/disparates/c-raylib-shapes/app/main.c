#include <raylib.h>

/* VAT-B05: finite mixed geometry, including a fractional float radius. */
void draw_shapes(int mode)
{
    switch (mode) {
    case -1:
        DrawCircle(30, 30, 12.5f, BLUE);
        DrawLine(8, 12, 52, 48, RED);
        break;
    case 2:
    case 3:
        DrawRectangle(5, 5, 50, 50, DARKGRAY);
        DrawCircle(30, 30, 10, GREEN);
        DrawCircle(30, 30, 12.3455, BLUE);
        break;
    default:
        DrawLine(52, 8, 8, 52, BLUE);
    }
}

int main(void)
{
    InitWindow(100, 100, "Shapes");
    while (!WindowShouldClose()) {
        BeginDrawing();
        ClearBackground(RAYWHITE);
        draw_shapes(-1);
        EndDrawing();
    }
    CloseWindow();
    return 0;
}
