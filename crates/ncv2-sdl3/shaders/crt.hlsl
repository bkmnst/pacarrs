// Same fixed profile as crt.frag, compiled to DXBC SM5.1 on Windows.
cbuffer Params : register(b0, space3) { float4 crt; };
Texture2D frame_texture : register(t0, space2);
SamplerState frame_sampler : register(s0, space2);
struct Input {float4 color:COLOR0; float2 uv:TEXCOORD0; float4 pos:SV_POSITION;};
float4 main(Input input):SV_Target {
    float beam=lerp(input.uv.x,input.uv.y,crt.y)*crt.x;
    float scan=1.0-crt.z*(0.5-0.5*cos(6.28318530718*beam));
    uint stripe=(uint)floor(input.pos.x)%3u;
    // FXC cannot assign through a dynamically indexed vector component.
    float dim=1.0-crt.w;
    float3 mask=float3(stripe==0u ? 1.0 : dim,
                      stripe==1u ? 1.0 : dim,
                      stripe==2u ? 1.0 : dim);
    float4 pixel=frame_texture.Sample(frame_sampler,input.uv)*input.color;
    return float4(saturate(pixel.rgb*scan*mask*1.07),pixel.a);
}
