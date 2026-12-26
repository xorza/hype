#include <metal_stdlib>
using namespace metal;

struct Rect {
    // Its lower left corner and its upper right one.
    packed_float4 place;
    packed_float4 color;
    float depth;
};

struct Root { const device Rect* rects; };

struct Corner {
    float4 place [[position]];
    float4 color [[flat]];
};

// The corners 0 to 3 are lower left, lower right, upper left and upper right.
[[vertex]] Corner main0(
    constant Root& root [[buffer(0)]],
    constant uint& draw [[buffer(3)]],
    uint vertex_nth [[vertex_id]],
    uint instance_nth [[instance_id]]) {
    Rect rect = root.rects[draw + instance_nth];
    Corner corner;
    corner.place = float4(
        (vertex_nth & 1) == 0 ? rect.place[0] : rect.place[2],
        (vertex_nth & 2) == 0 ? rect.place[1] : rect.place[3],
        rect.depth, 1);
    corner.color = rect.color;
    return corner;
}
