#include <metal_stdlib>
using namespace metal;

struct Rect {
    // Its lower left corner and its upper right one.
    packed_float4 place;
    packed_float4 color;
    float depth;
};

struct Root { const device Rect* rects; };

// Which rectangles the task chose.
struct Chosen { uint nth[4]; };

// Each group has four rectangles, and has those drawn that are seen at all.
[[object, max_total_threadgroups_per_mesh_grid(4)]] void main0(
    object_data Chosen& chosen [[payload]],
    mesh_grid_properties grid,
    constant Root& root [[buffer(0)]],
    uint3 group [[threadgroup_position_in_grid]]) {
    uint count = 0;
    for (uint nth = group.x * 4; nth < group.x * 4 + 4; nth++) {
        if (root.rects[nth].color[3] > 0) {
            chosen.nth[count++] = nth;
        }
    }
    grid.set_threadgroups_per_grid(uint3(count, 1, 1));
}
