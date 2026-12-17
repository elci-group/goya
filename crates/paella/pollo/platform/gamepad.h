// Paella supplies the validated profile above this platform adapter.
// Input is one active SDL joystick, with semantic edges shared by all apps.
#include <SDL2/SDL.h>
enum GoyaAction { GOYA_UP, GOYA_DOWN, GOYA_LEFT, GOYA_RIGHT, GOYA_ACTIVATE, GOYA_CANCEL, GOYA_IDLE };
typedef struct {
    SDL_Joystick *device;
    unsigned buttons, hat, stick;
} GoyaPad;

static inline void goya_connect(GoyaPad *p) {
    for (int i=0; !p->device && i<SDL_NumJoysticks(); ++i)
        p->device=SDL_JoystickOpen(i);
}

static inline unsigned goya_held(const GoyaPad *p) {
    return p->buttons | p->hat | p->stick;
}

// One directional action per deflection. Enter and release thresholds
// differ, preventing drift at the edge from repeatedly advancing focus.
static inline enum GoyaAction goya_input(GoyaPad *p, const SDL_Event *e) {
    if (e->type==SDL_JOYDEVICEADDED) {
        goya_connect(p);
        return GOYA_IDLE;
    }
    if (!p->device) return GOYA_IDLE;
    const SDL_JoystickID id=SDL_JoystickInstanceID(p->device);
    const unsigned before=goya_held(p);
    switch(e->type) {
    case SDL_JOYDEVICEREMOVED:
        if (e->jdevice.which==id) {
            SDL_JoystickClose(p->device);
            p->device=NULL;
            p->buttons=p->hat=p->stick=0;
            goya_connect(p);
        }
        return GOYA_IDLE;
    case SDL_JOYBUTTONDOWN:
    case SDL_JOYBUTTONUP:
        if (e->jbutton.which!=id) return GOYA_IDLE;
        for (int i=0;i<6;i++) if (e->jbutton.button==goya_buttons[i]) {
            if (e->type==SDL_JOYBUTTONDOWN) p->buttons|=1u<<i;
            else p->buttons&=~(1u<<i);
        }
        break;
    case SDL_JOYHATMOTION:
        if (e->jhat.which!=id || e->jhat.hat!=0) return GOYA_IDLE;
        p->hat=0;
        if (e->jhat.value&SDL_HAT_UP) p->hat=1u<<GOYA_UP;
        else if (e->jhat.value&SDL_HAT_DOWN) p->hat=1u<<GOYA_DOWN;
        else if (e->jhat.value&SDL_HAT_LEFT) p->hat=1u<<GOYA_LEFT;
        else if (e->jhat.value&SDL_HAT_RIGHT) p->hat=1u<<GOYA_RIGHT;
        break;
    case SDL_JOYAXISMOTION: {
        if (e->jaxis.which!=id) return GOYA_IDLE;
        const int axis=e->jaxis.axis, v=e->jaxis.value;
        if (axis!=goya_axes[0] && axis!=goya_axes[1]) return GOYA_IDLE;
        const unsigned neg=1u<<(axis==goya_axes[0]?GOYA_LEFT:GOYA_UP);
        const unsigned pos=neg<<1;
        if (v<=goya_release) p->stick&=~pos;
        if (v>=-goya_release) p->stick&=~neg;
        if (v>=goya_engage) p->stick|=pos;
        if (v<=-goya_engage) p->stick|=neg;
        break;
    }
    default: return GOYA_IDLE;
    }
    const unsigned pressed=goya_held(p)&~before;
    for (int i=0;i<6;i++) if (pressed&(1u<<i)) return (enum GoyaAction)i;
    return GOYA_IDLE;
}
