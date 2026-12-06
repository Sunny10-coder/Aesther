// AETHER Glass optical pass. Compiled at runtime (D3DCompile) and bound to the
// pipeline by aether-renderer. A full-screen triangle strip (4 verts) is drawn;
// the pixel shader refracts a backdrop texture with lens displacement, RGB
// chromatic dispersion, optional frosted blur and a Fresnel edge highlight.
// The `reveal` spring scales and fades the surface for show/hide morphing.

cbuffer GlassParams : register(b0)
{
    float  refraction;
    float  opacity;
    float  saturation;
    float  dispersion;
    float  highlight;
    float  time;
    float2 resolution;
    float4 tint;
    float  reveal;
    float  blur;
    float2 _pad;
};

Texture2D    Backdrop : register(t0);
SamplerState Samp     : register(s0);

struct VSOut { float4 pos : SV_POSITION; float2 uv : TEXCOORD0; };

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

// Rounded-rectangle signed distance in pixels; negative inside.
float rounded_box(float2 p, float2 half_size, float radius)
{
    float2 q = abs(p) - half_size + radius;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - radius;
}

// 9-tap frosted blur, radius scaled by `blur` (0 = off).
float3 sample_backdrop(float2 uv)
{
    if (blur <= 0.001)
        return Backdrop.Sample(Samp, uv).rgb;
    float2 px = blur * 2.5 / resolution;
    float3 acc = 0;
    [unroll] for (int y = -1; y <= 1; ++y)
        [unroll] for (int x = -1; x <= 1; ++x)
            acc += Backdrop.Sample(Samp, uv + float2(x, y) * px).rgb;
    return acc / 9.0;
}

float4 ps_main(VSOut i) : SV_TARGET
{
    // Reveal morph: the surface scales up from 92% around the centre.
    float scale = lerp(0.92, 1.0, saturate(reveal));
    float2 uv = (i.uv - 0.5) / scale + 0.5;
    float2 px_pos = (uv - 0.5) * resolution;
    float d = rounded_box(px_pos, resolution * 0.5 - 2.0, 26.0);
    float coverage = 1.0 - smoothstep(-1.0, 1.0, d);
    if (coverage <= 0.0)
        return float4(0, 0, 0, 0);

    float2 c = uv - 0.5;
    float2 disp = c * refraction * (1.0 + dot(c, c) * 6.0);
    disp += 0.002 * sin(time + uv.yx * 18.0);

    float3 col;
    col.r = sample_backdrop(uv - disp * (1.0 + dispersion)).r;
    col.g = sample_backdrop(uv - disp).g;
    col.b = sample_backdrop(uv - disp * (1.0 - dispersion)).b;

    float luma = dot(col, float3(0.299, 0.587, 0.114));
    col = lerp(float3(luma, luma, luma), col, saturation);
    col = lerp(col, tint.rgb, tint.a);
    col += fresnel_edge(uv);

    // Inner rim highlight along the top edge, as on curved glass.
    float rim = saturate(1.0 - abs(d + 3.0) / 3.0) * 0.12 * highlight;
    col += rim;

    float alpha = opacity * coverage * saturate(reveal);
    return float4(col * alpha, alpha);
}
