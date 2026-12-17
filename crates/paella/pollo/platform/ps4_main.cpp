// Pollo on PS4: OpenOrbis SDL2 for video and DualShock 4 input. Platform
// calls stay in this file; the core knows nothing about them.
//
// Input implemented in pollo-static/1: D-pad (as buttons or hat) and the
// left stick move focus, Cross activates, Circle records a cancel. The
// touchpad cursor and keyboard/mouse paths exist in the core but this SDL
// port reports neither, so they are not wired here (PAELLA-001 P3).
#include <SDL2/SDL.h>
#include <orbis/libkernel.h>

#include <algorithm>
#include <cstdio>
#include <vector>

#include "pollo.hpp"
#include "goya_gamepad.h"

namespace {

const char* kBundlePath = "/app0/assets/misc/pollo-scene.pscn";

std::vector<uint8_t> read_file(const char* path, std::string& error) {
    std::vector<uint8_t> out;
    FILE* f = std::fopen(path, "rb");
    if (!f) { error = std::string("cannot open ") + path; return out; }
    uint8_t buf[65536];
    size_t n;
    while ((n = std::fread(buf, 1, sizeof buf, f)) > 0) {
        if (out.size() + n > (512u << 20)) { error = "bundle larger than 512 MiB"; out.clear(); break; }
        out.insert(out.end(), buf, buf + n);
    }
    std::fclose(f);
    return out;
}

void present(SDL_Window* window, const std::vector<uint8_t>& rgba, uint32_t w, uint32_t h) {
    SDL_Surface* s = SDL_GetWindowSurface(window);
    if (!s || s->format->BytesPerPixel != 4) { std::printf("POLLO error: unsupported window surface\n"); return; }
    if (SDL_MUSTLOCK(s)) SDL_LockSurface(s);
    const SDL_PixelFormat* f = s->format;
    const uint32_t cw = std::min<uint32_t>(w, uint32_t(s->w)), ch = std::min<uint32_t>(h, uint32_t(s->h));
    for (uint32_t y = 0; y < ch; ++y) {
        uint32_t* row = reinterpret_cast<uint32_t*>(static_cast<uint8_t*>(s->pixels) + size_t(y) * s->pitch);
        const uint8_t* src = rgba.data() + size_t(y) * w * 4;
        for (uint32_t x = 0; x < cw; ++x) {
            const uint8_t* p = src + x * 4;  // opaque, so premultiplied == straight
            row[x] = (uint32_t(p[0]) << f->Rshift) | (uint32_t(p[1]) << f->Gshift) | (uint32_t(p[2]) << f->Bshift) | (f->Amask ? (0xFFu << f->Ashift) : 0u);
        }
    }
    if (SDL_MUSTLOCK(s)) SDL_UnlockSurface(s);
    SDL_UpdateWindowSurface(window);
}

void flush(pollo::Runtime& rt) {
    for (const auto& t : rt.drain_trace()) std::printf("POLLO-TRACE %s\n", pollo::trace_json(t).c_str());
}

[[noreturn]] void idle_forever() {
    for (;;) sceKernelUsleep(1000000);
}

}  // namespace

int main() {
    setvbuf(stdout, nullptr, _IONBF, 0);
    std::printf("POLLO %s %s inputs %s title \"%s\"\n", pollo::kVersion, pollo::kProfile, pollo::kInputsId, pollo::kTitle);
    if (SDL_Init(SDL_INIT_VIDEO | SDL_INIT_JOYSTICK) != 0) {
        std::printf("POLLO error: SDL_Init: %s\n", SDL_GetError());
        idle_forever();
    }
    SDL_Window* window = SDL_CreateWindow("pollo", SDL_WINDOWPOS_UNDEFINED, SDL_WINDOWPOS_UNDEFINED, 1920, 1080, 0);
    if (!window) {
        std::printf("POLLO error: SDL_CreateWindow: %s\n", SDL_GetError());
        idle_forever();
    }
    pollo::Runtime rt;
    std::string error;
    std::vector<uint8_t> bytes = read_file(kBundlePath, error);
    if (bytes.size() != pollo::kBundleSize && error.empty()) error = "bundle size differs from this build";
    if (!error.empty() || !rt.load(std::move(bytes), pollo::kBundleSha256, error)) {
        std::printf("POLLO error: %s\n", error.c_str());
        flush(rt);
        std::vector<uint8_t> red(size_t(1920) * 1080 * 4);
        for (size_t i = 0; i < red.size(); i += 4) { red[i] = 160; red[i + 1] = 24; red[i + 2] = 24; red[i + 3] = 255; }
        present(window, red, 1920, 1080);
        idle_forever();
    }
    flush(rt);
    const pollo::Bundle& b = rt.bundle();
    std::vector<uint8_t> frame(size_t(b.width) * b.height * 4);
    pollo::compose(b, rt.focus(), frame.data());
    present(window, frame, b.width, b.height);
    GoyaPad pad{};
    goya_connect(&pad);
    for (;;) {
        SDL_Event ev;
        if (!SDL_WaitEventTimeout(&ev, 250)) continue;
        const auto action = goya_input(&pad, &ev);
        if (action == GOYA_IDLE) continue;
        constexpr pollo::Input actions[] = {
            pollo::Input::Up, pollo::Input::Down, pollo::Input::Left,
            pollo::Input::Right, pollo::Input::Activate, pollo::Input::Cancel
        };
        pollo::Event event;
        event.input = actions[action];
        event.device = goya_device;
        const bool redraw = rt.handle(event);
        flush(rt);
        if (redraw) {
            pollo::compose(b, rt.focus(), frame.data());
            present(window, frame, b.width, b.height);
        }
    }
}
