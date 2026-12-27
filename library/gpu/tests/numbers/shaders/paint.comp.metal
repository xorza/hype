#include <metal_stdlib>
using namespace metal;

struct Image { texture2d<float, access::write> it; };

struct Root {
    uint texture;
    float blue;
};

// Red is how far right a pixel is, and green how far down.
[[kernel]] void main0(
    constant Root& root [[buffer(0)]],
    constant Image* images [[buffer(1)]],
    uint2 at [[thread_position_in_grid]]) {
    images[root.texture].it.write(float4(float2(at) / 255.0, root.blue, 1), at);
}
