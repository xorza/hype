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

struct Corner {
    float4 place [[position]];
    float4 color [[user(locn0), flat]];
};

using Rectangle = mesh<Corner, void, 4, 2, topology::triangle>;

// Each thread gives the corner of its number: lower left, lower right, upper left and upper right.
[[mesh]] void main0(
    Rectangle out,
    constant Root& root [[buffer(0)]],
    const object_data Chosen& chosen [[payload]],
    uint3 group [[threadgroup_position_in_grid]],
    uint corner_nth [[thread_index_in_threadgroup]]) {
    out.set_primitive_count(2);
    Rect rect = root.rects[chosen.nth[group.x]];
    Corner corner;
    corner.place = float4(
        (corner_nth & 1) == 0 ? rect.place[0] : rect.place[2],
        (corner_nth & 2) == 0 ? rect.place[1] : rect.place[3],
        rect.depth, 1);
    corner.color = rect.color;
    out.set_vertex(corner_nth, corner);
    if (corner_nth < 2) {
        uint3 corners = corner_nth == 0 ? uint3(0, 1, 2) : uint3(2, 1, 3);
        for (uint at = 0; at < 3; at++) {
            out.set_index(corner_nth * 3 + at, corners[at]);
        }
    }
}
