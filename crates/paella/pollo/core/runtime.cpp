// Focus, activation and the action trace: one action model for the pad,
// the touchpad cursor and keyboard/mouse (pollo-static/1 changes no state).
#include "pollo.hpp"

#include <cstdio>

namespace pollo {

bool Runtime::load(std::vector<uint8_t> bytes, const char* expect_sha256, std::string& error) {
    if (expect_sha256) {
        const std::string got = sha256_hex(bytes.data(), bytes.size());
        if (got != expect_sha256) {
            error = "bundle sha256 " + got + " does not match this build (" + expect_sha256 + ")";
            record("load-refused", kNone, "loader", error);
            return false;
        }
    }
    Bundle next;
    if (!parse_bundle(std::move(bytes), next, error)) {
        record("load-refused", kNone, "loader", error);
        return false;  // the previous scene, if any, stays
    }
    bundle_ = std::move(next);
    loaded_ = true;
    focus_ = bundle_.initial_focus;
    pressed_ = kNone;
    ++generation_;
    record("load", kNone, "loader", std::to_string(bundle_.buttons.size()) + " buttons");
    return true;
}

uint32_t Runtime::hit(int32_t x, int32_t y) const {
    // Topmost (last) button under the point, like the desktop runtime.
    for (size_t i = bundle_.buttons.size(); i-- > 0;) {
        const int32_t* r = bundle_.buttons[i].rect;
        if (x >= r[0] && y >= r[1] && x < r[2] && y < r[3]) return uint32_t(i);
    }
    return kNone;
}

void Runtime::record(const char* kind, uint32_t button, const char* device, const std::string& detail) {
    TraceRecord t;
    t.seq = ++seq_;
    t.kind = kind;
    if (button != kNone && button < bundle_.buttons.size()) {
        t.button = bundle_.buttons[button].name;
        t.iden = bundle_.buttons[button].iden;
    }
    t.device = device;
    t.detail = detail;
    trace_.push_back(t);
}

bool Runtime::handle(const Event& e) {
    if (!loaded_) return false;
    const uint32_t n = uint32_t(bundle_.buttons.size());
    const uint32_t before = focus_;
    switch (e.input) {
    case Input::Up:
    case Input::Down:
    case Input::Left:
    case Input::Right: {
        if (n == 0) break;
        if (focus_ == kNone || focus_ >= n) {
            focus_ = 0;  // the desktop rule: no focus moves to the first button
        } else {
            const uint32_t next = bundle_.buttons[focus_].nav[int(e.input)];
            if (next != kNone) focus_ = next;
        }
        break;
    }
    case Input::Activate:
        if (focus_ != kNone && focus_ < n) record("activate", focus_, e.device);
        break;
    case Input::Cancel:
        record("cancel", focus_, e.device);
        break;
    case Input::PointerDown: {
        const uint32_t b = hit(e.x, e.y);
        pressed_ = b;
        if (b != kNone) focus_ = b;
        break;
    }
    case Input::PointerUp: {
        const uint32_t b = hit(e.x, e.y);
        if (pressed_ != kNone && b == pressed_) record("activate", b, e.device);
        else if (pressed_ != kNone) record("cancel", pressed_, e.device, "released outside the pressed button");
        pressed_ = kNone;
        break;
    }
    case Input::PointerCancel:
        if (pressed_ != kNone) record("cancel", pressed_, e.device, "pointer cancelled");
        pressed_ = kNone;
        break;
    }
    if (focus_ != before) {
        record("focus", focus_, e.device);
        return true;
    }
    return false;
}

std::vector<TraceRecord> Runtime::drain_trace() {
    std::vector<TraceRecord> out;
    out.swap(trace_);
    return out;
}

static void esc(std::string& out, const std::string& s) {
    for (unsigned char c : s) {
        if (c == '"' || c == '\\') { out.push_back('\\'); out.push_back(char(c)); }
        else if (c < 0x20) { char buf[8]; std::snprintf(buf, sizeof buf, "\\u%04x", c); out += buf; }
        else out.push_back(char(c));
    }
}

std::string trace_json(const TraceRecord& r) {
    std::string o = "{\"seq\":" + std::to_string(r.seq) + ",\"kind\":\"";
    esc(o, r.kind);
    o += "\",\"button\":\"";
    esc(o, r.button);
    o += "\",\"iden\":\"";
    esc(o, r.iden);
    o += "\",\"device\":\"";
    esc(o, r.device);
    o += "\",\"detail\":\"";
    esc(o, r.detail);
    o += "\"}";
    return o;
}

}  // namespace pollo
