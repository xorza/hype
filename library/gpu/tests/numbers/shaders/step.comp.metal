#include <metal_stdlib>
using namespace metal;

struct Root {
    device uint* from;
    device uint* to;
    uint count;
    uint rounds;
};

// So many steps of a row in which each needs the one before it, which takes as long as they are many.
[[kernel]] void main0(constant Root& root [[buffer(0)]], uint at [[thread_position_in_grid]]) {
    if (at < root.count) {
        uint number = root.from[at];
        for (uint nth = 0; nth < root.rounds; nth++) {
            number = number * 3 + 1;
        }
        root.to[at] = number;
    }
}
