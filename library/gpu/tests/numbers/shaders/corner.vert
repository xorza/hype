#version 460
#extension GL_EXT_scalar_block_layout : require

// What `CornerRoot` of `draws.hype` is.
layout(push_constant, scalar) uniform Root {
    mat4 clip;
    mat3x4 turn;
    vec3 at;
} root;

layout(location = 0) out flat vec4 color;

void main() {
    gl_Position = root.clip * vec4(mat3(root.turn) * root.at, 1);
    color = vec4(0, 1, 0, 1);
}
