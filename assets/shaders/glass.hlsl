// AETHER Glass optical pass. Compiled at runtime (D3DCompile) and bound to the
// pipeline by aether-renderer. A full-screen triangle strip (4 verts) is drawn;
// the pixel shader refracts a backdrop texture with lens displacement, RGB
// chromatic dispersion and a Fresnel edge highlight. Not acrylic blur.

cbuffer GlassParams : register(b0)
{
    float refraction;
    float opacity;
    float saturation;
    float dispersion;
    float highlight;
    float time;
    float2 resolution;
    float4 tint;
};

Texture2D Backdrop : register(t0);
SamplerState Samp  : register(s0);

struct VSOut { float4 pos : SV_POSITION; float2 uv : TEXCOORD0; };

// Fullscreen triangle-strip quad generated from the vertex id. No vertex buffer.
VSOut vs_main(uint vid : SV_VertexID)
{
    float2 corners[4] = { float2(-1,-1), float2(-1,1), float2(1,-1), float2(1,1) };
    VSOut o;
    o.pos = float4(corners[vid], 0, 1);
    o.uv  = float2((corners[vid].x + 1) * 0.5, (1 - corners[vid].y) * 0.5);
    return o;
}

float fresnel_edge(float2 uv)
{
    float2 c = uv - 0.5;
    float r = saturate(length(c) * 2.0);
    return pow(r, 3.0) * highlight;
}

float4 ps_main(VSOut i) : SV_TARGET
{
    float2 c = i.uv - 0.5;
    // Curved-lens refractive displacement, stronger toward the edges.
    float2 disp = c * refraction * (1.0 + dot(c, c) * 6.0);
    // Subtle animated ripple so morphing is visibly live.
    disp += 0.002 * sin(time + i.uv.yx * 18.0);

    // Chromatic dispersion: sample each channel at a slightly different offset.
    float red   = Backdrop.Sample(Samp, i.uv - disp * (1.0 + dispersion)).r;
    float green = Backdrop.Sample(Samp, i.uv - disp).g;
    float blue  = Backdrop.Sample(Samp, i.uv - disp * (1.0 - dispersion)).b;
    float3 col = float3(red, green, blue);

    // Saturation control around luma.
    float luma = dot(col, float3(0.299, 0.587, 0.114));
    col = lerp(float3(luma, luma, luma), col, saturation);

    // Glass tint and Fresnel rim light.
    col = lerp(col, tint.rgb, tint.a);
    col += fresnel_edge(i.uv);

    return float4(col * opacity, opacity);
}
