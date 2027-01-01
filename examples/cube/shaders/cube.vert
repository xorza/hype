#version 460
#extension GL_EXT_buffer_reference : require
#extension GL_EXT_scalar_block_layout : require

// What `Corner` and `Root` of `main.hype` are.
struct Corner {
    vec3 at;
    vec3 out_of;
};

layout(buffer_reference, scalar) readonly buffer Corners { Corner at[]; };

layout(push_constant, scalar) uniform Root {
    mat4 clip;
    mat3x4 turn;
    Corners corners;
} root;

layout(location = 0) out vec3 color;

const vec3 LIGHT = vec3(0.48, 0.6, 0.64);

void main() {
    Corner corner = root.corners.at[gl_VertexIndex];
    gl_Position = root.clip * vec4(corner.at, 1);
    float light = 0.15 + 0.85 * max(dot(mat3(root.turn) * corner.out_of, LIGHT), 0);
    color = (0.55 + 0.45 * corner.out_of) * light;
}
