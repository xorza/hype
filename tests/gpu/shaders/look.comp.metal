#include <metal_stdlib>
using namespace metal;

struct Flat { texture2d<float> it; };
struct Layered { texture2d_array<float> it; };
struct Cube { texturecube<float> it; };
struct Volume { texture3d<float> it; };
struct Depths { depth2d<float> it; };
struct Reader { sampler it; };

struct Look {
    uint texture;
    uint reader;
    // 0 flat, 1 in layers, 2 a cube, 3 a volume, 4 flat and compared with `at.z`.
    uint kind;
    float level;
    packed_float3 at;
};

struct Root {
    const device Look* looks;
    device packed_float4* seen;
};

[[kernel]] void main0(
    constant Root& root [[buffer(0)]],
    constant Flat* flats [[buffer(1)]],
    constant Reader* readers [[buffer(2)]],
    uint nth [[thread_position_in_grid]]) {
    Look look = root.looks[nth];
    float3 at = look.at;
    sampler reader = readers[look.reader].it;
    float4 seen = float4(-1);
    if (look.kind == 0) {
        seen = flats[look.texture].it.sample(reader, at.xy, level(look.level));
    } else if (look.kind == 1) {
        constant Layered* layered = reinterpret_cast<constant Layered*>(flats);
        seen = layered[look.texture].it.sample(reader, at.xy, uint(rint(at.z)), level(look.level));
    } else if (look.kind == 2) {
        constant Cube* cubes = reinterpret_cast<constant Cube*>(flats);
        seen = cubes[look.texture].it.sample(reader, at, level(look.level));
    } else if (look.kind == 3) {
        constant Volume* volumes = reinterpret_cast<constant Volume*>(flats);
        seen = volumes[look.texture].it.sample(reader, at, level(look.level));
    } else {
        constant Depths* depths = reinterpret_cast<constant Depths*>(flats);
        seen = float4(depths[look.texture].it.sample_compare(reader, at.xy, at.z, level(look.level)));
    }
    root.seen[nth] = seen;
}
