/* Declaration-only stand-in for raygui 4.0's raygui.h (zlib). See raylib.h. */
#ifndef RAYGUI_H
#define RAYGUI_H
#include "raylib.h"
int GuiButton(Rectangle bounds, const char *text);
int GuiValueBox(Rectangle bounds, const char *text, int *value, int minValue, int maxValue, bool editMode);
#endif
