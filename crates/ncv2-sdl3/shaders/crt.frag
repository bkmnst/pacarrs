#version 450
// Native CRT profile: subtle scanlines and RGB aperture mask, no geometry warp.
layout(location=0) in vec4 color;
layout(location=1) in vec2 uv;
layout(location=0) out vec4 output_color;
layout(set=2,binding=0) uniform sampler2D frame_texture;
layout(set=3,binding=0) uniform Params { vec4 crt; };
void main() {
    float beam = mix(uv.x, uv.y, crt.y) * crt.x;
    float scan = 1.0 - crt.z * (0.5 - 0.5*cos(6.28318530718*beam));
    int stripe = int(floor(gl_FragCoord.x)) % 3;
    vec3 mask = vec3(1.0-crt.w);
    mask[stripe] = 1.0;
    vec4 pixel = texture(frame_texture, uv) * color;
    output_color = vec4(clamp(pixel.rgb * scan * mask * 1.07,0.0,1.0),pixel.a);
}
