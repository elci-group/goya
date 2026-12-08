typedef struct Color { unsigned char r,g,b,a; } Color;
#define BLUE  (Color){0,121,241,255}
#define GREEN (Color){0,228,48,255}
#define RED   (Color){230,41,55,255}
void DrawRectangle(int x, int y, int w, int h, Color c);
