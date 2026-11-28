#version 330
#extension GL_ARB_separate_shader_objects : require

// Color saturation around Rec. 709 luminance: 0 = greyscale, 1 = unchanged, 2 = double.

uniform sampler2D InSampler;

layout(std140) uniform SaturationConfig {
    float Saturation;
};

layout(location = 0) in vec2 texCoord;

layout(location = 0) out vec4 fragColor;

void main() {
    vec4 c = texture(InSampler, texCoord);
    float luma = dot(c.rgb, vec3(0.2126, 0.7152, 0.0722));
    fragColor = vec4(clamp(mix(vec3(luma), c.rgb, Saturation), 0.0, 1.0), c.a);
}
