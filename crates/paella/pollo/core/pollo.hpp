// Pollo: the native runtime that plays a POLLO-SCENE/1 bundle.
// Platform-independent core: no SDL, no Orbis, no desktop headers.
#pragma once
#include <cstddef>
#include <cstdint>
#include <string>
#include <vector>

namespace pollo {

// Written by Paella per build (build_info.cpp).
extern const char* const kInputsId;  // fingerprint of the build inputs, not a build ID
extern const char* const kTitle;
extern const char* const kBundleSha256;
extern const unsigned long kBundleSize;

constexpr const char* kVersion = "0.1.0";
constexpr const char* kProfile = "pollo-static/1";
constexpr uint32_t kNone = 0xFFFFFFFFu;

struct Op {
    uint8_t kind = 0;  // 1 rect, 2 sprite
    float rect[4] = {0, 0, 0, 0};
    uint8_t rgba[4] = {0, 0, 0, 0};
    uint32_t sprite = 0;
    float alpha = 1.0f;
};

struct Sprite {
    int32_t x = 0, y = 0;
    uint32_t w = 0, h = 0;
    size_t pixel_offset = 0;  // into Bundle::bytes
};

struct Button {
    std::string name;
    bool has_iden = false;
    std::string iden;
    int32_t rect[4] = {0, 0, 0, 0};
    uint32_t focus_sprite = kNone;
    uint32_t focus_insert = 0;
    uint32_t nav[4] = {kNone, kNone, kNone, kNone};  // up, down, left, right
};

struct Bundle {
    uint32_t width = 0, height = 0;
    std::vector<uint8_t> bytes;
    std::vector<Op> ops;
    std::vector<Sprite> sprites;
    std::vector<Button> buttons;
    uint32_t initial_focus = kNone;
};

// Bounds-checked parse. On failure returns false, sets `error`, and leaves
// `out` untouched.
bool parse_bundle(std::vector<uint8_t> bytes, Bundle& out, std::string& error);

std::string sha256_hex(const uint8_t* data, size_t len);

// Compose the frame for `focus` (a button index or kNone) into `rgba`,
// premultiplied RGBA8, width*height*4 bytes, on opaque white.
void compose(const Bundle& b, uint32_t focus, uint8_t* rgba);

enum class Input { Up, Down, Left, Right, Activate, Cancel, PointerDown, PointerUp, PointerCancel };

struct Event {
    Input input = Input::Activate;
    int32_t x = 0, y = 0;
    const char* device = "pad";
};

struct TraceRecord {
    uint64_t seq = 0;
    std::string kind;  // activate, cancel, focus, load, load-refused
    std::string button;
    std::string iden;
    std::string device;
    std::string detail;
};

std::string trace_json(const TraceRecord& r);

class Runtime {
public:
    // Transactional: the current scene stays when the new bundle is refused.
    // `expect_sha256` may be null to skip the build binding (host tests).
    bool load(std::vector<uint8_t> bytes, const char* expect_sha256, std::string& error);
    bool loaded() const { return loaded_; }
    const Bundle& bundle() const { return bundle_; }
    uint32_t focus() const { return focus_; }
    uint64_t generation() const { return generation_; }
    // Returns true when the frame changed.
    bool handle(const Event& e);
    std::vector<TraceRecord> drain_trace();

private:
    uint32_t hit(int32_t x, int32_t y) const;
    void record(const char* kind, uint32_t button, const char* device, const std::string& detail = "");
    Bundle bundle_;
    bool loaded_ = false;
    uint32_t focus_ = kNone;
    uint32_t pressed_ = kNone;
    uint64_t seq_ = 0;
    uint64_t generation_ = 0;
    std::vector<TraceRecord> trace_;
};

}  // namespace pollo
