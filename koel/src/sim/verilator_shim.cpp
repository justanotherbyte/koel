// C entry points koel loads with dlopen. The same file serves every circuit:
// koel verilates with `--prefix Vtop`, and finds signals by name at run time.
#include "Vtop.h"
#include "verilated.h"
#include "verilated_syms.h"
#include "verilated_vcd_c.h"

#include <cstdint>
#include <cstring>
#include <string>
#include <vector>

namespace {

struct Slot {
    void* data = nullptr;
    int type = VLVT_UNKNOWN;
    uint32_t width = 0;
};

struct Koel {
    VerilatedContext ctx;
    Vtop* model = nullptr;
    VerilatedVcdC* vcd = nullptr;  // null unless a VCD was asked for
    std::vector<Slot> slots;
};

// Scope teardown, $finish and error paths use the thread-local
// Verilated::threadContextp(), which otherwise falls back to the last context
// built in this library. Without this, two models on two threads deadlock on free.
Koel* pin(void* p) {
    auto* k = static_cast<Koel*>(p);
    Verilated::threadContextp(&k->ctx);
    return k;
}

// Verilator keeps escaped names with their backslash and trailing space.
std::string bare(const char* name) {
    std::string n(name);
    if (!n.empty() && n[0] == '\\') {
        n.erase(0, 1);
        if (!n.empty() && n.back() == ' ') n.pop_back();
    }
    return n;
}

}  // namespace

extern "C" {

// `vcd` is a path to dump every signal to, or null.
void* koel_new(uint32_t signals, const char* vcd) {
    auto* k = new Koel;  // the context constructor pins itself on this thread
    k->ctx.threads(1);   // the default starts nproc - 1 idle workers per model
    if (vcd) k->ctx.traceEverOn(true);  // must precede the model
    k->model = new Vtop{&k->ctx};
    // 1ns per eval, as the Icarus testbench's `#1`. After the model, whose constructor sets 1ps.
    k->ctx.timeunit(-9);
    k->ctx.timeprecision(-9);
    if (vcd) {
        k->vcd = new VerilatedVcdC;
        k->model->trace(k->vcd, 99);
        k->vcd->open(vcd);
    }
    k->model->eval();
    k->slots.resize(signals);
    return k;
}

void koel_free(void* p) {
    auto* k = pin(p);
    k->model->final();
    if (k->vcd) {
        k->vcd->close();
        delete k->vcd;
    }
    delete k->model;
    delete k;
}

void koel_eval(void* p) {
    auto* k = pin(p);
    k->model->eval();
    if (k->vcd) k->vcd->dump(k->ctx.time());
    k->ctx.timeInc(1);
}

// Inputs live in scope TOP.TOP (the model's ports); everything else in the module's scope.
// Returns 0 on success, 1 if no variable has this name and storage kind.
int koel_bind(void* p, uint32_t id, const char* name, int input, uint32_t width) {
    auto* k = pin(p);
    for (const auto& scope : *k->ctx.scopeNameMap()) {
        bool ports = std::strcmp(scope.first, "TOP.TOP") == 0;
        if (ports != (input != 0)) continue;
        const auto* vars = scope.second->varsp();
        if (!vars) continue;
        for (const auto& var : *vars) {
            if (bare(var.first) == name) {
                // The u64 and words paths each handle one storage kind; anything else would read 0.
                if ((width > 64) != (var.second.vltype() == VLVT_WDATA)) return 1;
                k->slots[id] = Slot{var.second.datap(), var.second.vltype(), width};
                return 0;
            }
        }
    }
    return 1;
}

void koel_set(void* p, uint32_t id, uint64_t v) {
    const Slot& s = static_cast<Koel*>(p)->slots[id];
    switch (s.type) {
        case VLVT_UINT8: *static_cast<CData*>(s.data) = static_cast<CData>(v); break;
        case VLVT_UINT16: *static_cast<SData*>(s.data) = static_cast<SData>(v); break;
        case VLVT_UINT32: *static_cast<IData*>(s.data) = static_cast<IData>(v); break;
        case VLVT_UINT64: *static_cast<QData*>(s.data) = v; break;
        default: break;
    }
}

uint64_t koel_get(void* p, uint32_t id) {
    const Slot& s = static_cast<Koel*>(p)->slots[id];
    switch (s.type) {
        case VLVT_UINT8: return *static_cast<CData*>(s.data);
        case VLVT_UINT16: return *static_cast<SData*>(s.data);
        case VLVT_UINT32: return *static_cast<IData*>(s.data);
        case VLVT_UINT64: return *static_cast<QData*>(s.data);
        default: return 0;
    }
}

// Signals over 64 bits are VlWide: 32-bit EData words, least significant first.
// `words` holds ceil(width / 64) little-endian u64s.
void koel_set_words(void* p, uint32_t id, const uint64_t* words) {
    const Slot& s = static_cast<Koel*>(p)->slots[id];
    if (s.type != VLVT_WDATA) return;
    auto* d = static_cast<EData*>(s.data);
    uint32_t n = (s.width + 31) / 32;
    for (uint32_t i = 0; i < n; ++i) d[i] = static_cast<EData>(words[i / 2] >> (32 * (i % 2)));
    // Verilator's generated code assumes the bits above the width are zero.
    if (s.width % 32) d[n - 1] &= (EData{1} << (s.width % 32)) - 1;
}

void koel_get_words(void* p, uint32_t id, uint64_t* words) {
    const Slot& s = static_cast<Koel*>(p)->slots[id];
    if (s.type != VLVT_WDATA) return;
    const auto* d = static_cast<const EData*>(s.data);
    uint32_t n = (s.width + 31) / 32;
    for (uint32_t i = 0; i < n; ++i) words[i / 2] |= static_cast<uint64_t>(d[i]) << (32 * (i % 2));
}

}  // extern "C"
