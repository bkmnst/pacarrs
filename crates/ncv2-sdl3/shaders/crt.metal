#include <metal_stdlib>
using namespace metal;
struct Input {float4 color [[user(locn0)]]; float2 uv [[user(locn1)]];};
fragment float4 main0(Input input [[stage_in]], float4 pos [[position]],
                     constant float4 &crt [[buffer(0)]],
                     texture2d<float> frame_texture [[texture(0)]],sampler frame_sampler [[sampler(0)]]) {
    float beam=mix(input.uv.x,input.uv.y,crt.y)*crt.x;
    float scan=1.0-crt.z*(0.5-0.5*cos(6.28318530718*beam));
    int stripe=int(floor(pos.x))%3;
    float3 mask=float3(1.0-crt.w);
    mask[stripe]=1.0;
    float4 pixel=frame_texture.sample(frame_sampler,input.uv)*input.color;
    return float4(clamp(pixel.rgb*scan*mask*1.07,0.0,1.0),pixel.a);
}
