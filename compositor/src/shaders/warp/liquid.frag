#version 300 es

// A drop of glass: the window frosted to its average colours while it is in
// flight, clearing up into the window itself as it arrives, with the icon it
// was lifted from fading over it near the icon. Cut to a rounded shape in the
// quadrilateral's own coordinates, so the corners bend with it.

precision highp float;

// The frost reads small copies of the window, each half the size of the one
// before (drawn by the GPU, in place of mipmaps), and blends the two around its
// depth. A small golden-angle spiral of taps, a texel and a half of each copy
// wide, smooths the blocks that magnifying a small copy alone would show.
const int FROST_TAPS = 8;
const float FROST_SPREAD = 1.5;
const float GOLDEN_ANGLE = 2.39996323;
// How far the glass is lifted towards white, all over and at its rim.
const float SHEEN = 0.10;
const float RIM_SHEEN = 0.22;
// Width of the rim's light, physical pixels.
const float RIM_WIDTH = 6.0;
// The furthest the carried icon is pressed out of its own proportions; a
// shape longer than that shows the icon centred in it instead.
const float ICON_SQUEEZE = 1.1;

// The sharper of the two copies around the frost's depth, and the one half its
// size, with how far between them the frost lies.
uniform sampler2D tex;
uniform sampler2D softer;
uniform float blend;
uniform sampler2D icon;
uniform float alpha;
uniform vec4 corners_top;
uniform vec4 corners_bottom;
// The window within the canvas: u, v, width, height.
uniform vec4 content;
// Corner radius and edge softness in physical pixels, how much of the
// window shows, how much of the icon.
uniform vec4 shape;

in vec2 v_grid;

out vec4 color;

float rounded_box(in vec2 p, in vec2 b, in float r);

void main() {
    vec2 size = vec2(
        mix(distance(corners_top.xy, corners_top.zw), distance(corners_bottom.xy, corners_bottom.zw), v_grid.y),
        mix(distance(corners_top.xy, corners_bottom.xy), distance(corners_top.zw, corners_bottom.zw), v_grid.x)
    );
    float d = rounded_box((v_grid - 0.5) * size, size * 0.5, shape.x);
    float coverage = clamp(0.5 - d / (fwidth(d) + shape.y), 0.0, 1.0);
    if (coverage <= 0.0) {
        discard;
    }

    float reveal = shape.z;
    vec2 at = content.xy + v_grid * content.zw;
    // A window wholly revealed reads one place: itself, sharp.
    float spread = FROST_SPREAD * (1.0 - reveal);
    vec2 sharper_reach = spread / vec2(textureSize(tex, 0));
    vec2 softer_reach = spread / vec2(textureSize(softer, 0));
    vec4 sharp = vec4(0.0);
    vec4 soft = vec4(0.0);
    for (int i = 0; i < FROST_TAPS; i++) {
        float t = (float(i) + 0.5) / float(FROST_TAPS);
        vec2 direction = vec2(cos(float(i) * GOLDEN_ANGLE), sin(float(i) * GOLDEN_ANGLE)) * sqrt(t);
        sharp += texture(tex, at + direction * sharper_reach);
        soft += texture(softer, at + direction * softer_reach);
    }
    vec4 window = mix(sharp, soft, blend) / float(FROST_TAPS);
    float rim = 1.0 - smoothstep(0.0, RIM_WIDTH, -d);
    vec3 frost = mix(window.rgb / max(window.a, 1e-3), vec3(1.0), SHEEN + RIM_SHEEN * rim);
    vec4 body = mix(vec4(frost, 1.0), window, reveal);
    vec2 icon_size = vec2(textureSize(icon, 0));
    vec2 icon_box = min(size, icon_size * min(size.x / icon_size.x, size.y / icon_size.y) * ICON_SQUEEZE);
    vec2 icon_uv = (v_grid - 0.5) * size / icon_box + 0.5;
    vec2 icon_edge = (0.5 - abs(icon_uv - 0.5)) * icon_box;
    vec4 carried = texture(icon, icon_uv) * clamp(min(icon_edge.x, icon_edge.y) + 0.5, 0.0, 1.0);

    color = mix(body, carried, shape.w) * (coverage * alpha);
}
