#version 330
#extension GL_ARB_separate_shader_objects : require

// Lunar-style temporal accumulation (Super Secret Settings lineage):
// soft-sampled history + capped blend so trails stay smooth instead of muddy.

uniform sampler2D CurrSampler;
uniform sampler2D PrevSampler;

layout(std140) uniform BlurConfig {
    float Strength;
};

layout(location = 0) in vec2 texCoord;

layout(location = 0) out vec4 fragColor;

void main() {
    vec4 curr = texture(CurrSampler, texCoord);
    vec2 texel = 1.0 / vec2(textureSize(CurrSampler, 0));

    // Soft history kernel softens ghost edges (closer to Lunar V1/V2 feel).
    vec4 prev = texture(PrevSampler, texCoord) * 0.40;
    prev += texture(PrevSampler, texCoord + vec2(texel.x, 0.0)) * 0.15;
    prev += texture(PrevSampler, texCoord - vec2(texel.x, 0.0)) * 0.15;
    prev += texture(PrevSampler, texCoord + vec2(0.0, texel.y)) * 0.15;
    prev += texture(PrevSampler, texCoord - vec2(0.0, texel.y)) * 0.15;

    float a = clamp(Strength, 0.0, 0.78);
    // Keep a little current-frame punch so the world does not wash out.
    vec3 mixed = mix(curr.rgb, prev.rgb, a);
    fragColor = vec4(mix(curr.rgb, mixed, 0.92), curr.a);
}
