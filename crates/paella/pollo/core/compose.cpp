// Software compositor. Bit-identical to Bundle::compose in
// crates/paella/src/bundle.rs: same rounding, same order.
#include "pollo.hpp"

#include <algorithm>
#include <math.h>

namespace pollo {
namespace {

inline uint32_t div255(uint32_t x) { return (x + 128 + ((x + 128) >> 8)) >> 8; }

inline float cover(float lo, float hi, uint32_t p) {
    float v = std::min(hi, float(p) + 1.0f) - std::max(lo, float(p));
    return std::min(std::max(v, 0.0f), 1.0f);
}

void fill_rect(uint8_t* px, uint32_t w, uint32_t h, const float* r, const uint8_t* rgba) {
    const float x0 = std::max(r[0], 0.0f), y0 = std::max(r[1], 0.0f);
    const float x1 = std::min(r[2], float(w)), y1 = std::min(r[3], float(h));
    if (!(x0 < x1) || !(y0 < y1)) return;
    const uint32_t ye = std::min(uint32_t(::ceilf(y1)), h), xe = std::min(uint32_t(::ceilf(x1)), w);
    for (uint32_t y = uint32_t(::floorf(y0)); y < ye; ++y) {
        const float cy = cover(y0, y1, y);
        for (uint32_t x = uint32_t(::floorf(x0)); x < xe; ++x) {
            const float c = cy * cover(x0, x1, x);
            const uint32_t a = uint32_t(::roundf(float(rgba[3]) * c));
            if (a == 0) continue;
            uint8_t* d = px + (size_t(y) * w + x) * 4;
            const uint32_t src[4] = {div255(rgba[0] * a), div255(rgba[1] * a), div255(rgba[2] * a), a};
            const uint32_t inv = 255 - a;
            for (int k = 0; k < 4; ++k) d[k] = uint8_t(std::min<uint32_t>(src[k] + div255(d[k] * inv), 255));
        }
    }
}

void blit(const Bundle& b, uint8_t* px, uint32_t index, float alpha) {
    const Sprite& s = b.sprites[index];
    const uint8_t* sp = b.bytes.data() + s.pixel_offset;
    const float r = ::roundf(alpha * 255.0f);
    const uint32_t a = uint32_t(r < 0.0f ? 0.0f : (r > 255.0f ? 255.0f : r));
    for (int64_t sy = 0; sy < int64_t(s.h); ++sy) {
        const int64_t y = int64_t(s.y) + sy;
        if (y < 0 || y >= int64_t(b.height)) continue;
        for (int64_t sx = 0; sx < int64_t(s.w); ++sx) {
            const int64_t x = int64_t(s.x) + sx;
            if (x < 0 || x >= int64_t(b.width)) continue;
            const uint8_t* q = sp + size_t(sy * s.w + sx) * 4;
            uint8_t* d = px + size_t(y * b.width + x) * 4;
            const uint32_t src[4] = {div255(q[0] * a), div255(q[1] * a), div255(q[2] * a), div255(q[3] * a)};
            const uint32_t inv = 255 - src[3];
            for (int k = 0; k < 4; ++k) d[k] = uint8_t(std::min<uint32_t>(src[k] + div255(d[k] * inv), 255));
        }
    }
}

}  // namespace

void compose(const Bundle& b, uint32_t focus, uint8_t* px) {
    std::fill(px, px + size_t(b.width) * b.height * 4, uint8_t(255));
    const Button* f = (focus != kNone && focus < b.buttons.size() && b.buttons[focus].focus_sprite != kNone) ? &b.buttons[focus] : nullptr;
    for (size_t i = 0; i < b.ops.size(); ++i) {
        if (f && f->focus_insert == i) blit(b, px, f->focus_sprite, 1.0f);
        const Op& op = b.ops[i];
        if (op.kind == 1) fill_rect(px, b.width, b.height, op.rect, op.rgba);
        else blit(b, px, op.sprite, op.alpha);
    }
    if (f && f->focus_insert == b.ops.size()) blit(b, px, f->focus_sprite, 1.0f);
}

}  // namespace pollo
