/* Declaration-only stand-in for raylib 5.0's raylib.h, for Disparates C
 * fixtures. It declares only what the fixtures use, with raylib 5.0's
 * signatures and colour values. raylib is zlib-licensed; this file holds
 * no raylib implementation. It is not project source: extract with
 * `-isystem ../../c-sysroot`. */
#ifndef RAYLIB_H
#define RAYLIB_H
#include <stdbool.h>

typedef struct Color { unsigned char r, g, b, a; } Color;
typedef struct Rectangle { float x, y, width, height; } Rectangle;

#define RAYWHITE (Color){ 245, 245, 245, 255 }
#define DARKGRAY (Color){ 80, 80, 80, 255 }
#define BLUE     (Color){ 0, 121, 241, 255 }
#define GREEN    (Color){ 0, 228, 48, 255 }
#define RED      (Color){ 230, 41, 55, 255 }

void InitWindow(int width, int height, const char *title);
bool WindowShouldClose(void);
void CloseWindow(void);
void SetTargetFPS(int fps);
void BeginDrawing(void);
void EndDrawing(void);
void ClearBackground(Color color);
void DrawRectangle(int posX, int posY, int width, int height, Color color);
void DrawCircle(int centerX, int centerY, float radius, Color color);
void DrawLine(int startPosX, int startPosY, int endPosX, int endPosY, Color color);
void DrawText(const char *text, int posX, int posY, int fontSize, Color color);
const char *TextFormat(const char *text, ...);
#endif
