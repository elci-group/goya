// POLLO-SCENE/1 reader. Every offset and count is checked before use; see
// docs/POLLO-SCENE-1.md. Mirrors crates/paella/src/bundle.rs (decode).
#include "pollo.hpp"

#include <cmath>
#include <cstring>

namespace pollo {
namespace {

constexpr size_t kHeader = 64, kOp = 24, kSprite = 20, kButton = 56;
constexpr uint32_t kMaxDim = 8192, kMaxOps = 1u << 20, kMaxSprites = 1u << 16, kMaxButtons = 4096;
constexpr uint32_t kMaxStrings = 1u << 20, kMaxPixels = 256u << 20;

uint32_t u32(const uint8_t* p) { return uint32_t(p[0]) | uint32_t(p[1]) << 8 | uint32_t(p[2]) << 16 | uint32_t(p[3]) << 24; }
float f32(const uint8_t* p) {
    uint32_t v = u32(p);
    float f;
    std::memcpy(&f, &v, 4);
    return f;
}
bool within(uint64_t size, uint64_t off, uint64_t len) { return off >= kHeader && off <= size && len <= size - off; }

}  // namespace

// Strict UTF-8, as Rust's str::from_utf8: no overlong forms, no surrogates,
// nothing above U+10FFFF.
static bool valid_utf8(const uint8_t* s, size_t n) {
    size_t i = 0;
    while (i < n) {
        const uint8_t c = s[i];
        if (c < 0x80) { ++i; continue; }
        size_t len;
        uint8_t lo = 0x80, hi = 0xBF;
        if (c >= 0xC2 && c <= 0xDF) len = 2;
        else if (c == 0xE0) { len = 3; lo = 0xA0; }
        else if (c == 0xED) { len = 3; hi = 0x9F; }
        else if (c >= 0xE1 && c <= 0xEF) len = 3;
        else if (c == 0xF0) { len = 4; lo = 0x90; }
        else if (c >= 0xF1 && c <= 0xF3) len = 4;
        else if (c == 0xF4) { len = 4; hi = 0x8F; }
        else return false;
        if (n - i < len) return false;
        if (s[i + 1] < lo || s[i + 1] > hi) return false;
        for (size_t k = 2; k < len; ++k)
            if (s[i + k] < 0x80 || s[i + k] > 0xBF) return false;
        i += len;
    }
    return true;
}

bool parse_bundle(std::vector<uint8_t> bytes, Bundle& out, std::string& error) {
    const uint64_t size = bytes.size();
    const uint8_t* b = bytes.data();
    if (size < kHeader || std::memcmp(b, "PSCN", 4) != 0) { error = "not a POLLO-SCENE bundle"; return false; }
    if ((b[4] | b[5] << 8) != 1 || (b[6] | b[7] << 8) != kHeader) { error = "unsupported bundle version"; return false; }
    Bundle n;
    n.width = u32(b + 8);
    n.height = u32(b + 12);
    if (u32(b + 16) != size) { error = "size field differs from the file"; return false; }
    if (n.width == 0 || n.height == 0 || n.width > kMaxDim || n.height > kMaxDim) { error = "frame size out of range"; return false; }
    const uint32_t nops = u32(b + 20), op_off = u32(b + 24), nsp = u32(b + 28), sp_off = u32(b + 32);
    const uint32_t nbt = u32(b + 36), bt_off = u32(b + 40), st_off = u32(b + 44), st_len = u32(b + 48);
    const uint32_t px_off = u32(b + 52), px_len = u32(b + 56);
    n.initial_focus = u32(b + 60);
    if (nops > kMaxOps || nsp > kMaxSprites || nbt > kMaxButtons || st_len > kMaxStrings || px_len > kMaxPixels) { error = "bundle exceeds limits"; return false; }
    if (!within(size, op_off, uint64_t(nops) * kOp) || !within(size, sp_off, uint64_t(nsp) * kSprite) ||
        !within(size, bt_off, uint64_t(nbt) * kButton) || !within(size, st_off, st_len) || !within(size, px_off, px_len)) {
        error = "section outside the bundle";
        return false;
    }
    n.sprites.reserve(nsp);
    for (uint32_t i = 0; i < nsp; ++i) {
        const uint8_t* p = b + sp_off + size_t(i) * kSprite;
        Sprite s;
        s.x = int32_t(u32(p));
        s.y = int32_t(u32(p + 4));
        s.w = u32(p + 8);
        s.h = u32(p + 12);
        const uint32_t po = u32(p + 16);
        if (s.w == 0 || s.h == 0 || s.w > kMaxDim || s.h > kMaxDim) { error = "sprite size out of range"; return false; }
        const uint64_t len = uint64_t(s.w) * s.h * 4;
        if (uint64_t(po) + len > px_len) { error = "sprite pixels outside the pixel section"; return false; }
        s.pixel_offset = size_t(px_off) + po;
        n.sprites.push_back(s);
    }
    n.ops.reserve(nops);
    for (uint32_t i = 0; i < nops; ++i) {
        const uint8_t* p = b + op_off + size_t(i) * kOp;
        Op op;
        op.kind = p[0];
        if (op.kind == 1) {
            for (int k = 0; k < 4; ++k) {
                op.rect[k] = f32(p + 4 + 4 * k);
                if (!std::isfinite(op.rect[k])) { error = "non-finite rect"; return false; }
            }
            std::memcpy(op.rgba, p + 20, 4);
        } else if (op.kind == 2) {
            op.sprite = u32(p + 4);
            op.alpha = f32(p + 8);
            if (op.sprite >= nsp || !(op.alpha >= 0.0f && op.alpha <= 1.0f)) { error = "sprite op out of range"; return false; }
        } else {
            error = "unknown op kind";
            return false;
        }
        n.ops.push_back(op);
    }
    auto str = [&](uint32_t off, uint32_t len, std::string& s) {
        if (uint64_t(off) + len > st_len) return false;
        if (!valid_utf8(b + st_off + off, len)) return false;
        s.assign(reinterpret_cast<const char*>(b + st_off + off), len);
        return true;
    };
    n.buttons.reserve(nbt);
    for (uint32_t i = 0; i < nbt; ++i) {
        const uint8_t* p = b + bt_off + size_t(i) * kButton;
        Button bt;
        if (!str(u32(p), u32(p + 4), bt.name)) { error = "button name outside the string section or not UTF-8"; return false; }
        if (u32(p + 8) != kNone) {
            bt.has_iden = true;
            if (!str(u32(p + 8), u32(p + 12), bt.iden)) { error = "button iden outside the string section or not UTF-8"; return false; }
        }
        for (int k = 0; k < 4; ++k) bt.rect[k] = int32_t(u32(p + 16 + 4 * k));
        bt.focus_sprite = u32(p + 32);
        bt.focus_insert = u32(p + 36);
        for (int k = 0; k < 4; ++k) bt.nav[k] = u32(p + 40 + 4 * k);
        if ((bt.focus_sprite != kNone && bt.focus_sprite >= nsp) || bt.focus_insert > nops) { error = "button references outside the bundle"; return false; }
        for (uint32_t v : bt.nav)
            if (v != kNone && v >= nbt) { error = "button navigation outside the button table"; return false; }
        n.buttons.push_back(bt);
    }
    if (n.initial_focus != kNone && n.initial_focus >= nbt) { error = "initial focus outside the button table"; return false; }
    n.bytes = std::move(bytes);
    out = std::move(n);
    return true;
}

}  // namespace pollo
