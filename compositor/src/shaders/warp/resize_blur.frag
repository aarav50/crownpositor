#version 300 es

// A window's content frosted while it changes size. The blur deepens with
// `strength` by reading ever smaller copies of the content, each half the
// size of the one before (drawn by the GPU, in place of mipmaps), blending
// the two copies around the depth wanted. A small golden-angle spiral of taps,
// a texel or two of each copy wide, smooths the blocks a copy alone would show.
// At strength 0 the taps meet in one place: the content, untouched.

precision highp float;

const float SPREAD = 2.0;
const int TAPS = 8;
const float GOLDEN_ANGLE = 2.39996323;

// The sharper of the two copies, and the one half its size.
uniform sampler2D tex;
uniform sampler2D softer;
// How far between the two copies the blur lies, 0 to 1.
uniform float blend;
uniform float alpha;
uniform vec4 window;
// Blur strength from 0 to 1, then the corner radius in physical pixels.
uniform vec2 blur;

in vec2 v_uv;

out vec4 color;

float rounded_box(in vec2 p, in vec2 b, in float r);

void main() {
    float d = rounded_box((v_uv - 0.5) * window.zw, window.zw * 0.5, blur.y);
    float coverage = clamp(0.5 - d / max(fwidth(d), 1e-4), 0.0, 1.0);
    if (coverage <= 0.0) {
        discard;
    }

    float spread = SPREAD * min(blur.x * 8.0, 1.0);
    vec2 sharper_reach = spread / vec2(textureSize(tex, 0));
    vec2 softer_reach = spread / vec2(textureSize(softer, 0));
    vec4 sharp = vec4(0.0);
    vec4 soft = vec4(0.0);
    for (int i = 0; i < TAPS; i++) {
        float t = (float(i) + 0.5) / float(TAPS);
        vec2 direction = vec2(cos(float(i) * GOLDEN_ANGLE), sin(float(i) * GOLDEN_ANGLE)) * sqrt(t);
        sharp += texture(tex, v_uv + direction * sharper_reach);
        soft += texture(softer, v_uv + direction * softer_reach);
    }
    color = mix(sharp, soft, blend) / float(TAPS) * (coverage * alpha);
}
