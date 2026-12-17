// Allan Clarity Engine, adapted from Allan 0.5.3 (GPL-3.0-or-later).

cbuffer Params : register(b0) {
    uint  g_width;
    uint  g_height;
    float g_strength;
    uint  g_depth_width;
    uint  g_depth_height;
    uint  g_has_depth;
    uint  g_depth_inverted;
    uint  g_pad;
};

Texture2D<float4> g_src   : register(t0);
Texture2D<float>  g_depth : register(t1);
RWTexture2D<float4> g_dst : register(u0);

float3 sanitize(float3 c) {
    return float3(
        (c.r > 0.0) ? min(c.r, 65000.0) : 0.0,
        (c.g > 0.0) ? min(c.g, 65000.0) : 0.0,
        (c.b > 0.0) ? min(c.b, 65000.0) : 0.0
    );
}

float4 load_clamped(int2 p) {
    int2 q = clamp(p, int2(0, 0), int2((int)g_width - 1, (int)g_height - 1));
    return g_src.Load(int3(q, 0));
}

float3 to_work(float3 c) {
    c = sanitize(c);
#if SHARPEN_HDR
    // Hue-preserving perceptual Reinhard: maps linear [0, +inf) -> [0, 1)
    // with ~gamma-2 perceptual spacing in shadows/midtones and smooth roll-off
    // on bright specular highlights.
    float m = max(c.r, max(c.g, c.b));
    float tm = sqrt(m / (1.0 + m));
    return (m > 1e-6) ? c * (tm / m) : float3(0.0, 0.0, 0.0);
#else
    return saturate(c);
#endif
}

float3 from_work(float3 t, float max_linear) {
#if SHARPEN_HDR
    t = max(t, 0.0);
    float tm = max(t.r, max(t.g, t.b));
    if (tm <= 1e-6) {
        return float3(0.0, 0.0, 0.0);
    }
    float u = min(tm, 0.9999);
    float u2 = u * u;
    float m = u2 / max(1.0 - u2, 1e-4);
    // Bound linear peak relative to local neighborhood so highlights never
    // spike near the Reinhard asymptote into bloom blowups or fireflies.
    m = min(m, max_linear * 1.25 + 0.25);
    return t * (m / tm);
#else
    return saturate(t);
#endif
}

float fast_luma(float3 c) {
    return 0.25 * c.r + 0.5 * c.g + 0.25 * c.b;
}

float max3(float3 v) {
    return max(v.r, max(v.g, v.b));
}

[numthreads(8, 8, 1)]
void main(uint3 tid : SV_DispatchThreadID) {
    if (tid.x >= g_width || tid.y >= g_height) {
        return;
    }
    int2 pos = int2(tid.xy);
    float4 center = load_clamped(pos);
    float3 b_lin = sanitize(load_clamped(pos + int2( 0, -1)).rgb);
    float3 d_lin = sanitize(load_clamped(pos + int2(-1,  0)).rgb);
    float3 e_lin = sanitize(center.rgb);
    float3 f_lin = sanitize(load_clamped(pos + int2( 1,  0)).rgb);
    float3 h_lin = sanitize(load_clamped(pos + int2( 0,  1)).rgb);

    float3 b = to_work(b_lin);
    float3 d = to_work(d_lin);
    float3 e = to_work(e_lin);
    float3 f = to_work(f_lin);
    float3 h = to_work(h_lin);

    float max_lin = max(max(max(max3(b_lin), max3(d_lin)), max(max3(f_lin), max3(h_lin))), max3(e_lin));
    float s = saturate(g_strength);

#if SHARPEN_MODE == 1
    // AMD FidelityFX CAS (Contrast Adaptive Sharpening) with 3x3 soft min/max.
    float3 a_lin = sanitize(load_clamped(pos + int2(-1, -1)).rgb);
    float3 c_lin = sanitize(load_clamped(pos + int2( 1, -1)).rgb);
    float3 g_lin = sanitize(load_clamped(pos + int2(-1,  1)).rgb);
    float3 i_lin = sanitize(load_clamped(pos + int2( 1,  1)).rgb);
    float3 a = to_work(a_lin);
    float3 c = to_work(c_lin);
    float3 g = to_work(g_lin);
    float3 i = to_work(i_lin);
    max_lin = max(max_lin, max(max(max3(a_lin), max3(c_lin)), max(max3(g_lin), max3(i_lin))));

    float3 mnRGB = min(min(min(d, e), min(f, b)), h);
    float3 mnRGB2 = min(mnRGB, min(min(a, c), min(g, i)));
    mnRGB += mnRGB2;

    float3 mxRGB = max(max(max(d, e), max(f, b)), h);
    float3 mxRGB2 = max(mxRGB, max(max(a, c), max(g, i)));
    mxRGB += mxRGB2;

    float3 rcpMRGB = rcp(max(mxRGB, 1e-5));
    float3 ampRGB = sqrt(saturate(min(mnRGB, 2.0 - mxRGB) * rcpMRGB));

    // Scale linearly from 0.0 (off) to 1.0 (full official CAS peak -1/5) so
    // low values (0.1..0.3) are genuinely subtle instead of jumping straight
    // to -1/8.
    float3 wRGB = ampRGB * (-0.2 * s);
    float3 rcpWeightRGB = rcp(1.0 + 4.0 * wRGB);
    float3 outRGB = (b * wRGB + d * wRGB + f * wRGB + h * wRGB + e) * rcpWeightRGB;
#elif SHARPEN_MODE == 2
    // Allan Clarity Engine: Depth-Protected HDR RCAS + Perceptual Local Micro-Contrast.
    // Sky, distant clouds, and deep horizon fog stay at 0% amplification (zero cloud
    // noise or skyscraper-sky halos), while foreground/midground geometry (characters,
    // cars, roads, buildings, signs) gains crisp edge clarity and subtle material pop.
    float geoMask = 1.0;
    if (g_has_depth != 0u && g_depth_width > 0u && g_depth_height > 0u) {
        int2 dmax = int2((int)g_depth_width - 1, (int)g_depth_height - 1);
        float2 dscale = float2((float)g_depth_width / max((float)g_width, 1.0), (float)g_depth_height / max((float)g_height, 1.0));
        int2 dp = clamp(int2((float2(pos) + 0.5) * dscale), int2(0, 0), dmax);
        float zC = g_depth.Load(int3(dp, 0));
        float zN = g_depth.Load(int3(clamp(dp + int2( 0, -1), int2(0, 0), dmax), 0));
        float zS = g_depth.Load(int3(clamp(dp + int2( 0,  1), int2(0, 0), dmax), 0));
        float zW = g_depth.Load(int3(clamp(dp + int2(-1,  0), int2(0, 0), dmax), 0));
        float zE = g_depth.Load(int3(clamp(dp + int2( 1,  0), int2(0, 0), dmax), 0));
        if (g_depth_inverted != 0u) {
            float zMin = min(zC, min(min(zN, zS), min(zW, zE)));
            // Reverse-Z: 0 = sky/infinity; fade in smoothly over far horizon fog.
            geoMask = smoothstep(0.00006, 0.0010, zMin);
        } else {
            float zMax = max(zC, max(max(zN, zS), max(zW, zE)));
            geoMask = 1.0 - smoothstep(0.9990, 0.99994, zMax);
        }
    }

    float3 a_lin = sanitize(load_clamped(pos + int2(-1, -1)).rgb);
    float3 c_lin = sanitize(load_clamped(pos + int2( 1, -1)).rgb);
    float3 g_lin = sanitize(load_clamped(pos + int2(-1,  1)).rgb);
    float3 i_lin = sanitize(load_clamped(pos + int2( 1,  1)).rgb);
    float3 a = to_work(a_lin);
    float3 c = to_work(c_lin);
    float3 g = to_work(g_lin);
    float3 i = to_work(i_lin);
    max_lin = max(max_lin, max(max(max3(a_lin), max3(c_lin)), max(max3(g_lin), max3(i_lin))));

    float bL = fast_luma(b);
    float dL = fast_luma(d);
    float eL = fast_luma(e);
    float fL = fast_luma(f);
    float hL = fast_luma(h);

    float nz = 0.25 * (bL + dL + fL + hL) - eL;
    float maxL = max(max(max(bL, dL), max(fL, hL)), eL);
    float minL = min(min(min(bL, dL), min(fL, hL)), eL);
    nz = saturate(abs(nz) * rcp(max(maxL - minL, 1e-5)));
    nz = -0.5 * nz + 1.0;

    float3 mn4 = min(min(b, d), min(f, h));
    float3 mx4 = max(max(b, d), max(f, h));
    float3 hitMin = min(mn4, e) * rcp(max(4.0 * mx4, 1e-5));
    float3 hitMax = (1.0 - max(mx4, e)) * rcp(min(4.0 * mn4 - 4.0, -1e-5));
    float3 lobeRGB = max(-hitMin, hitMax);

    if (geoMask <= 0.0001 || s <= 0.0) {
        g_dst[pos] = center;
        return;
    }
    float sEff = s * geoMask;
    float lobe = max(-0.1875, min(max3(lobeRGB), 0.0)) * sEff * nz;
    float3 rcasRGB = (lobe * (b + d + f + h) + e) * rcp(4.0 * lobe + 1.0);

    // Subtle perceptual local micro-contrast (clamped to local 3x3 neighborhood so
    // materials & midtones gain depth without halos or crushed blacks).
    float3 avg9 = (e * 4.0 + (b + d + f + h) * 2.0 + (a + c + g + i)) * (1.0 / 16.0);
    float3 mn9 = min(min(mn4, e), min(min(a, c), min(g, i)));
    float3 mx9 = max(max(mx4, e), max(max(a, c), max(g, i)));
    // Attenuate clarity in very deep shadows and ultra-bright highlights to preserve filmic roll-off.
    float midWeight = smoothstep(0.03, 0.14, eL) * (1.0 - smoothstep(0.78, 0.96, eL));
    float3 detail = rcasRGB - avg9;
    float3 outRGB = clamp(rcasRGB + detail * (0.28 * sEff * nz * midWeight), mn9 * 0.96, mx9 * 1.04);
#else
    // AMD FidelityFX RCAS (Robust Contrast Adaptive Sharpening) with single-
    // pixel denoise damping and analytical anti-ringing lobe bounds.
    float bL = fast_luma(b);
    float dL = fast_luma(d);
    float eL = fast_luma(e);
    float fL = fast_luma(f);
    float hL = fast_luma(h);

    float nz = 0.25 * (bL + dL + fL + hL) - eL;
    float maxL = max(max(max(bL, dL), max(fL, hL)), eL);
    float minL = min(min(min(bL, dL), min(fL, hL)), eL);
    nz = saturate(abs(nz) * rcp(max(maxL - minL, 1e-5)));
    nz = -0.5 * nz + 1.0;

    float3 mn4 = min(min(b, d), min(f, h));
    float3 mx4 = max(max(b, d), max(f, h));

    float3 hitMin = min(mn4, e) * rcp(max(4.0 * mx4, 1e-5));
    float3 hitMax = (1.0 - max(mx4, e)) * rcp(min(4.0 * mn4 - 4.0, -1e-5));
    float3 lobeRGB = max(-hitMin, hitMax);

    // RCAS limit: 0.25 - 1/16 = 0.1875.
    float lobe = max(-0.1875, min(max3(lobeRGB), 0.0)) * s * nz;
    float3 outRGB = (lobe * (b + d + f + h) + e) * rcp(4.0 * lobe + 1.0);
#endif

    g_dst[pos] = float4(from_work(outRGB, max_lin), center.a);
}
