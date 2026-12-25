# Custom shaders

A Mesh3D's `shader` property takes a `.wgsl` file from your project. In it, write one function
that decides each pixel's color before lighting:

```wgsl
fn material(base: vec4<f32>, uv: vec2<f32>, world: vec3<f32>, normal: vec3<f32>, time: f32) -> vec4<f32> {
    // Blue stripes that scroll up the object.
    let stripe = step(0.5, fract(world.y * 4.0 + time));
    return vec4<f32>(mix(base.rgb, vec3<f32>(0.1, 0.4, 1.0), stripe), base.a);
}
```

| Input | |
|---|---|
| `base` | the texture times the mesh's `color` (what you'd normally see before lighting) |
| `uv` | the texture position (already scaled by `uv_scale_x/y`) |
| `world` | where this pixel is in the world, in metres |
| `normal` | which way the surface faces |
| `time` | seconds since the game (or editor) started, for animation |

What it returns is then lit, shadowed and fogged like any other surface (or shown as it is, if
the mesh is `unlit`). An alpha below 0.01 cuts a hole.

The language is [WGSL](https://www.w3.org/TR/WGSL/). A few useful pieces: `sin`, `cos`,
`fract`, `step`, `smoothstep`, `mix`, `clamp`, `length`, `dot`, `vec3<f32>(r, g, b)`.

If the shader has a mistake, the Console shows the error with its line, and the mesh is drawn
normally until the file is fixed (saving it reloads it).

## Node shaders (no code)

A node shader (`.jshader`, + Asset → Node shader) is made of boxes joined by wires, and goes
wherever a `.wgsl` file does: a Sprite2D's or Mesh3D's `shader`, DRAW_SPRITE's `shader:`, the
graphics setting `post_shader` or POST_SHADER. Pick what it's for at the top (Sprite, Full
screen, 3D material), then:

- Add boxes from the list on the left, or right click the canvas (Space or Tab: at the mouse).
- Drag from an output's dot to an input's dot to wire them; drag a wire's end off an input to
  take it away, or let go on the empty canvas to pick a box to wire it into.
- Inputs that aren't wired take a number or color typed on the box; `(uv)` and `(base)` mean the
  pixel's own place and color.
- The wire into **Output** is each pixel's color.

For a **3D material**, Output also takes **emission** (light the surface gives off itself, not
darkened by shade) and **normal** (which way it faces, for the lighting), and there are 3D boxes:
Camera (its position and the view direction), Fresnel (rims), Noise 3D (clouds through space that
don't stretch), Triplanar (a picture laid on from three sides, no UVs needed) and Bump (a height,
like a noise, turned into a normal that looks raised).

The **Preview** in the canvas's corner shows the shader as last applied: on a sphere, cube or
plane lit by a sun for 3D (drag it to turn), or on a picture for 2D; pick the picture at the top.

Dot colors say what a wire carries: green a number, blue two numbers (a place), yellow three,
pink a color. Math boxes work on numbers and colors alike (each part on its own).

**Apply as you change** writes the file as you go, so the blueprint view shows it at once; the
**WGSL** button shows the code the boxes make (to learn from, or to start a `.wgsl` from).
Undo, Delete and Duplicate have keys of their own over the canvas (GEX settings → Shortcuts).

## Sprite shaders

A Sprite2D's `shader` property (and DRAW_SPRITE's `shader:` option) takes a `.wgsl` file with
one function that decides each pixel's color:

```wgsl
fn sprite(base: vec4<f32>, uv: vec2<f32>, world: vec2<f32>, time: f32, values: vec4<f32>) -> vec4<f32> {
    // A white flash that fades in and out (values.x says how strong).
    let k = (sin(time * 6.0) * 0.5 + 0.5) * values.x;
    return vec4<f32>(mix(base.rgb, vec3<f32>(1.0), k), base.a);
}
```

| Input | |
|---|---|
| `base` | the picture's pixel times the sprite's color and opacity, with its effects (brightness, hue...), as it would be drawn |
| `uv` | where in the texture this pixel is (0 to 1; inside the frame, for sprite sheets) |
| `world` | where this pixel is in the 2D world |
| `time` | seconds since the game started |
| `values` | the sprite's `value_1` to `value_4` (or DRAW_SPRITE's `values: [a, b, c, d]`): numbers scripts can change every frame |

Colors are as they look on screen, 0 to 1. `sprite_texture(uv)` reads the picture anywhere
(without the sprite's color), for outlines, blurs or a shader that ignores the tint. What
`sprite` returns is drawn with the sprite's blend; an alpha near 0 draws nothing.

`screen_uv_here()` is where the pixel is on the screen (0, 0 the top-left, 1, 1 the
bottom-right), and `screen_texture(uv)` reads what has already been drawn under the sprite, for
heat haze, water, glass and lenses. A sprite whose shader uses `screen_texture` is drawn after a
copy of the picture so far is made (one copy for a run of such sprites in a row, so keep them on
one layer), and so it can't see itself or the other sprites of that run. Heat haze over a fire:

```wgsl
fn sprite(base: vec4<f32>, uv: vec2<f32>, world: vec2<f32>, time: f32, values: vec4<f32>) -> vec4<f32> {
    let here = screen_uv_here();
    let per_unit = dpdx(here.x) / dpdx(world.x); // screen uv per world unit
    let wave = sin(floor(world.y / 4.0) * 1.7 + time * 9.0);
    return vec4<f32>(screen_texture(here + vec2<f32>(round(wave) * 4.0 * per_unit, 0.0)).rgb, 1.0);
}
```

With the graphics setting `idle_fps`, a game draws less often while its picture stays the same. A
sprite whose shader uses `time` keeps it at full speed, unless the shader moves in steps and says so
in a comment: `// steps_per_second: 12` (up to `idle_fps`), with `floor(time * 12.0) / 12.0` for its time.

GameMaker shaders port straight over: `texture2D(gm_BaseTexture, v_vTexcoord)` is
`sprite_texture(uv)`, `v_vColour * texture2D(...)` is `base`, and a uniform is one of `values`.

## Full-screen shaders

A full-screen shader runs over the finished picture (after everything is drawn, color grading
included). Set it for the whole game with the graphics setting `post_shader`, or from a script
with `POST_SHADER(file, [a, b, c, d])` (NULL turns it off). The file defines one function:

```wgsl
fn post(color: vec4<f32>, uv: vec2<f32>, time: f32, values: vec4<f32>) -> vec4<f32> {
    // A red flash, values.x strong (0 to 1), fading toward the edges.
    let d = distance(uv, vec2<f32>(0.5));
    return mix(color, vec4<f32>(1.0, 0.0, 0.0, 1.0), values.x * smoothstep(0.2, 0.8, d));
}
```

`color` is the pixel (screen colors, 0 to 1), `uv` where it is (0, 0 the top-left, 1, 1 the
bottom-right), `time` the game's time in seconds and `values` the four numbers POST_SHADER gave.
`post_texture(uv)` reads the picture anywhere, for waves, blurs and color fringes:

```wgsl
fn post(color: vec4<f32>, uv: vec2<f32>, time: f32, values: vec4<f32>) -> vec4<f32> {
    let wobble = vec2<f32>(sin(uv.y * 40.0 + time * 6.0) * 0.004 * values.x, 0.0);
    return post_texture(uv + wobble);
}
```

## Sprite effects without a shader

Sprite2D (and DRAW_SPRITE) also have built-in effects that cost nothing extra: `brightness`
(-1 to 1, added), `hue` (degrees around the color wheel: Scratch's color effect is hue =
color / 200 × 360), `saturation` (1 normal, 0 grey) and `invert` (0 to 1).
