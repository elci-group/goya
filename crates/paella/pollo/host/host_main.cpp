// pollo-host: the Pollo core with a headless driver, for regression tests
// and desktop comparison. Not a PS4 program.
//
//   pollo-host [--bundle FILE] [--any-bundle] [--events LIST] [--frame OUT.rgba] [--reload FILE]...
//   pollo-host --parse-only FILE...        (fuzz driver: parse + compose each file)
//
// LIST is comma-separated: U D L R X (activate) O (cancel) PD:x:y PU:x:y PC.
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

#include "pollo.hpp"

static std::vector<uint8_t> slurp(const std::string& p, bool& ok) {
    std::vector<uint8_t> out;
    FILE* f = std::fopen(p.c_str(), "rb");
    ok = f != nullptr;
    if (!f) return out;
    uint8_t buf[65536];
    size_t n;
    while ((n = std::fread(buf, 1, sizeof buf, f)) > 0) out.insert(out.end(), buf, buf + n);
    std::fclose(f);
    return out;
}

static void flush(pollo::Runtime& rt) {
    for (const auto& t : rt.drain_trace()) std::printf("%s\n", pollo::trace_json(t).c_str());
}

int main(int argc, char** argv) {
    std::string bundle_path, events, frame_path;
    std::vector<std::string> reloads;
    bool any = false;
    if (argc > 1 && std::strcmp(argv[1], "--parse-only") == 0) {
        int accepted = 0, refused = 0;
        std::string verdicts;
        for (int i = 2; i < argc; ++i) {
            bool ok;
            auto bytes = slurp(argv[i], ok);
            pollo::Bundle b;
            std::string err;
            if (ok && pollo::parse_bundle(std::move(bytes), b, err)) {
                std::vector<uint8_t> frame(size_t(b.width) * b.height * 4);
                pollo::compose(b, b.initial_focus, frame.data());
                for (uint32_t f = 0; f < b.buttons.size() && f < 8; ++f) pollo::compose(b, f, frame.data());
                ++accepted;
                verdicts += 'A';
            } else {
                ++refused;
                verdicts += 'R';
            }
        }
        std::printf("{\"accepted\":%d,\"refused\":%d,\"verdicts\":\"%s\"}\n", accepted, refused, verdicts.c_str());
        return 0;
    }
    for (int i = 1; i < argc; ++i) {
        std::string a = argv[i];
        auto next = [&]() { return i + 1 < argc ? std::string(argv[++i]) : std::string(); };
        if (a == "--bundle") bundle_path = next();
        else if (a == "--any-bundle") any = true;
        else if (a == "--events") events = next();
        else if (a == "--frame") frame_path = next();
        else if (a == "--reload") reloads.push_back(next());
        else { std::fprintf(stderr, "unknown argument %s\n", a.c_str()); return 2; }
    }
    if (bundle_path.empty()) {
        std::string self = argv[0];
        size_t slash = self.rfind('/');
        bundle_path = (slash == std::string::npos ? std::string(".") : self.substr(0, slash)) + "/scene.pscn";
    }
    pollo::Runtime rt;
    bool ok;
    std::string err;
    auto bytes = slurp(bundle_path, ok);
    if (!ok || !rt.load(std::move(bytes), any ? nullptr : pollo::kBundleSha256, err)) {
        flush(rt);
        std::fprintf(stderr, "pollo-host: %s: %s\n", bundle_path.c_str(), ok ? err.c_str() : "unreadable");
        return 3;
    }
    flush(rt);
    size_t pos = 0;
    while (pos < events.size()) {
        size_t comma = events.find(',', pos);
        std::string tok = events.substr(pos, comma == std::string::npos ? std::string::npos : comma - pos);
        pos = comma == std::string::npos ? events.size() : comma + 1;
        pollo::Event e;
        e.device = "host-script";
        int x = 0, y = 0;
        if (tok == "U") e.input = pollo::Input::Up;
        else if (tok == "D") e.input = pollo::Input::Down;
        else if (tok == "L") e.input = pollo::Input::Left;
        else if (tok == "R") e.input = pollo::Input::Right;
        else if (tok == "X") e.input = pollo::Input::Activate;
        else if (tok == "O") e.input = pollo::Input::Cancel;
        else if (tok == "PC") { e.input = pollo::Input::PointerCancel; e.device = "pointer"; }
        else if (std::sscanf(tok.c_str(), "PD:%d:%d", &x, &y) == 2) { e.input = pollo::Input::PointerDown; e.x = x; e.y = y; e.device = "pointer"; }
        else if (std::sscanf(tok.c_str(), "PU:%d:%d", &x, &y) == 2) { e.input = pollo::Input::PointerUp; e.x = x; e.y = y; e.device = "pointer"; }
        else { std::fprintf(stderr, "bad event %s\n", tok.c_str()); return 2; }
        rt.handle(e);
        flush(rt);
    }
    for (const auto& r : reloads) {
        auto rb = slurp(r, ok);
        if (!ok) { std::printf("{\"kind\":\"reload-unreadable\"}\n"); continue; }
        rt.load(std::move(rb), nullptr, err);
        flush(rt);
    }
    std::printf("{\"final_focus\":%d,\"generation\":%llu}\n", rt.focus() == pollo::kNone ? -1 : int(rt.focus()), (unsigned long long)rt.generation());
    if (!frame_path.empty()) {
        const auto& b = rt.bundle();
        std::vector<uint8_t> frame(size_t(b.width) * b.height * 4);
        pollo::compose(b, rt.focus(), frame.data());
        FILE* f = std::fopen(frame_path.c_str(), "wb");
        if (!f) return 4;
        std::fwrite(frame.data(), 1, frame.size(), f);
        std::fclose(f);
    }
    return 0;
}
