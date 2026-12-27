#include <metal_stdlib>
using namespace metal;

struct Root {
    device uint* from;
    device uint* to;
    uint count;
    uint factor;
};

// Each number times the factor, and its place added.
[[kernel]] void main0(constant Root& root [[buffer(0)]], uint at [[thread_position_in_grid]]) {
    if (at < root.count) {
        root.to[at] = root.from[at] * root.factor + at;
    }
}
