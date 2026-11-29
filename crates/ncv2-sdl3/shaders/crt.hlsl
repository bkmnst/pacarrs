// Same fixed profile as crt.frag, compiled to DXBC SM5.1 on Windows.
cbuffer Params : register(b0, space3) { float4 crt; };
Texture2D frame_texture : register(t0, space2);
SamplerState frame_sampler : register(s0, space2);
struct Input {float4 color:COLOR0; float2 uv:TEXCOORD0; float4 pos:SV_POSITION;};
float4 main(Input input):SV_Target {
    float beam=lerp(input.uv.x,input.uv.y,crt.y)*crt.x;
    float scan=1.0-crt.z*(0.5-0.5*cos(6.28318530718*beam));
    int stripe=(int)floor(input.pos.x)%3;
    float3 mask=float3(1.0-crt.w,1.0-crt.w,1.0-crt.w);
    mask[stripe]=1.0;
    float4 pixel=frame_texture.Sample(frame_sampler,input.uv)*input.color;
    return float4(saturate(pixel.rgb*scan*mask*1.07),pixel.a);
}
