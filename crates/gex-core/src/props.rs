//! What each built-in property is: which section of the Inspector it sits in, the
//! choices or range it takes, and a line of help (shown on hover and in the docs).

use crate::object::ObjectKind;

#[derive(Clone, Copy, Debug, Default)]
pub struct PropInfo {
    pub group: &'static str,
    pub choices: &'static [&'static str],
    /// Slider range (min, max) for numbers; None = any value.
    pub range: Option<(f64, f64)>,
    pub doc: &'static str,
}

const BLEND: &[&str] = &["normal", "add", "multiply"];
const FILTER: &[&str] = &["project", "pixel", "smooth"];
const ANCHOR: &[&str] = &["top_left", "top", "top_right", "left", "center", "right", "bottom_left", "bottom", "bottom_right"];

/// The Inspector section a property belongs in.
fn group(kind: ObjectKind, k: &str) -> &'static str {
    use ObjectKind::*;
    match kind {
        Light3D => match k {
            "shadows" | "shadow_strength" | "shadow_bias" => "Shadows",
            _ => "Main",
        },
        Environment => match k {
            "sky_top" | "sky_horizon" | "ground" | "sky_texture" | "sky_energy" => "Sky",
            "ambient" | "ambient_energy" => "Ambient light",
            k if k.starts_with("fog") => "Fog",
            "shadow_distance" | "shadow_split" => "Shadows",
            _ => "Effects",
        },
        Camera3D => match k {
            "ortho" | "ortho_size" | "near" | "far" => "Projection",
            _ => "Main",
        },
        Body2D | Body3D => match k {
            "body" | "shape" | "width" | "height" | "depth" | "radius" => "Main",
            "modulate" => "Look",
            "vx" | "vy" | "vz" | "spin" | "spin_x" | "spin_y" | "spin_z" | "on_floor" => "Motion (live)",
            "layer" | "mask" => "Collision layers",
            k if k.starts_with("joint") => "Joint",
            _ => "Physics",
        },
        Collider2D | Collider3D => match k {
            "layer" | "mask" => "Collision layers",
            _ => "Main",
        },
        Sprite2D if matches!(k, "brightness" | "hue" | "saturation" | "invert" | "shader") || k.starts_with("value_") => "Effects",
        Sprite2D if k.starts_with("video") => "Video",
        Particles2D if matches!(k, "hframes" | "vframes" | "anim_fps" | "frame_random" | "frame_count") => "Animation",
        Particles2D if matches!(k, "start_rotation" | "start_rotation_random" | "align" | "spin") => "Turning",
        _ => match k {
            k if kind == Mesh3D && (k.starts_with("face_") || k.starts_with("hide_")) => "Advanced texture settings",
            "opacity" | "blend" | "filter" | "lit" | "modulate" | "sides" | "emissive_color" | "rim" | "rim_color" | "alpha_cut" | "on_top" | "fog" | "receive_shadows"
            | "cast_shadows" | "draw_distance" | "unlit" | "specular" | "emissive" | "normal_map" | "shader" | "flip_h" | "flip_v" | "glow" => "Look",
            k if k.starts_with("uv_") || k.starts_with("parallax") || k.starts_with("repeat") || k == "slice" || k == "part" => "Look",
            k if k.starts_with("roughness") || k.starts_with("metallic") || k.starts_with("reflect") || k.starts_with("height_") || k.starts_with("ao_") || k == "model_maps" => "Material",
            "heightmap" | "terrain_detail" => "Terrain",
            "animations" | "animation" | "hframes" | "vframes" | "frame" | "anim_time" | "anim_blend" => "Animation",
            k if k.starts_with("anim_") => "Animation",
            _ => "Main",
        },
    }
}

/// Everything known about a built-in property (custom properties get the defaults).
pub fn info(kind: ObjectKind, k: &str) -> PropInfo {
    use ObjectKind::*;
    let g = group(kind, k);
    let p = |choices: &'static [&'static str], range: Option<(f64, f64)>, doc: &'static str| PropInfo { group: g, choices, range, doc };
    match (kind, k) {
        // ---- look, shared ----
        (Label2D, "align") => p(&["left", "center", "right"], None, "Which point of the text sits at the label's position, across: its left edge, middle or right edge (lines line up the same way)."),
        (Label2D, "valign") => p(&["top", "middle", "bottom"], None, "Which point of the text sits at the label's position, up and down."),
        (Label2D, "wrap_width") => p(&[], None, "Lines longer than this many pixels break at a space (0: no wrapping)."),
        (Label2D, "outline") => p(&[], Some((0.0, 8.0)), "An outline around the letters this many pixels wide (0: none), in outline_color."),
        (Button, "clickable") => p(&[], None, "Clicks reach it (on_pressed). Off: it ignores the mouse but looks the same (disabled also greys it out)."),
        (_, "clickable") => p(&[], None, "Mouse events reach it (on_mouse_enter, on_mouse_leave, on_clicked, on_click_held, on_click_released). Only that: shown or hidden, solid or not, it's the same."),
        (Sprite2D, "mouse_precise") => p(&[], None, "Mouse events (on_mouse_enter, on_clicked...) only count the picture's visible pixels, not its whole rectangle."),
        (Sprite2D, "brightness") => p(&[], Some((-1.0, 1.0)), "Lighter (up to 1, white) or darker (down to -1, black): added to every color."),
        (Sprite2D, "hue") => p(&[], Some((0.0, 360.0)), "Turns every color around the color wheel by this many degrees (red becomes green at 120)."),
        (Sprite2D, "saturation") => p(&[], Some((0.0, 2.0)), "How colorful: 1 as drawn, 0 grey, above 1 stronger."),
        (Sprite2D, "invert") => p(&[], Some((0.0, 1.0)), "Inverts the colors (1), like a photo negative; in between fades to it."),
        (Sprite2D, "shader") => p(&[], None, "A .wgsl file with fn sprite(...) that decides each pixel's color (see Custom shaders in the docs). value_1 to value_4 reach it as values.x to values.w."),
        (Sprite2D, "value_1") | (Sprite2D, "value_2") | (Sprite2D, "value_3") | (Sprite2D, "value_4") => p(&[], None, "A number for the custom shader (values.x, .y, .z, .w); scripts can change it every frame."),
        (Particles2D, "start_rotation") => p(&[], None, "The angle each particle starts at, in degrees."),
        (Particles2D, "start_rotation_random") => p(&[], Some((0.0, 360.0)), "Up to this many degrees added at random to each particle's starting angle (360: any angle)."),
        (Particles2D, "align") => p(&[], None, "Each particle faces the way it's moving (its rotation is added on top)."),
        (Particles2D, "size_random") => p(&[], Some((0.0, 1.0)), "Particles are up to this much smaller at random (0.3: between 70% and 100% of size)."),
        (Particles2D, "gravity_direction") => p(&[], None, "Which way gravity pulls, in degrees: 90 down, -90 up, 0 right."),
        (Particles2D, "damping") => p(&[], Some((0.0, 10.0)), "How quickly particles slow down: the share of their speed lost each second (negative speeds them up)."),
        (Particles2D, "hframes") | (Particles2D, "vframes") => p(&[], None, "The texture is a sheet of frames this many across / down; particles play through them."),
        (Particles2D, "anim_fps") => p(&[], None, "Frames a second for animated particles; 0 plays the frames once over each particle's life (stretched to fit)."),
        (Particles2D, "frame_random") => p(&[], None, "Each particle starts on a random frame of the sheet (and plays on from there)."),
        (Particles2D, "frame_count") => p(&[], None, "How many frames the sheet has, when its last row isn't full (0: every cell)."),
        (Particles2D, "three_colors") => p(&[], None, "Particles go from color to color_mid (halfway through their life) to color_end, instead of straight from color to color_end."),
        (Particles2D, "color_mid") => p(&[], None, "The color halfway through a particle's life, when three_colors is on."),
        (Particles2D, "aspect") => p(&[], None, "Particle height as a share of its width (size): 1 square; use the texture's height / width to keep its shape."),
        (Particles2D, "lifetime_random") => p(&[], Some((0.0, 1.0)), "Each particle lives up to this much longer or shorter at random (0.2: 80% to 120% of lifetime)."),
        (Particles2D, "acceleration") => p(&[], None, "Speed gained each second along the way it's going, in pixels per second (negative slows it down to a stop)."),
        (Particles2D, "direction_wiggle") => p(&[], None, "Particles weave from side to side by up to this many degrees as they fly."),
        (Particles2D, "area_width") | (Particles2D, "area_height") => p(&[], None, "Particles start anywhere in a rectangle this wide and tall around the emitter (both 0: the area circle instead)."),
        (Canvas2D, "solid") => p(&[], None, "A wall the size of the canvas (turned and scaled with it; solid_shape: box or circle): bodies and MOVE stop at it. No Collider2D needed. It stays put."),
        (Canvas2D, "solid_shape") => p(&["box", "circle"], None, "The shape of a solid canvas: its box (turning with it), or a circle as wide as it."),
        (Sprite3D, "solid") => p(&[], None, "A thin wall the size of the sprite (as it's placed and turned, not as a billboard faces the camera): bodies stop at it. It never moves."),
        (Sprite2D, "solid_shape") => p(&["box", "circle"], None, "The shape of a solid sprite: its box (turning with it), or a circle as wide as the sprite."),
        (Sprite2D, "solid") => p(&[], None, "A wall the size of the sprite (turned and scaled with it; solid_shape: box or circle): bodies and MOVE stop at it, and on_collide events reach it. No Collider2D needed. It stays put (it isn't pushed or knocked about)."),
        (_, "opacity") => p(&[], Some((0.0, 1.0)), "How see-through it is: 1 solid, 0 invisible (it still runs and collides)."),
        (_, "blend") => p(BLEND, None, "How it mixes with what's behind: normal covers, add glows (fire, lasers), multiply darkens (shadows, stains)."),
        (_, "filter") => p(FILTER, None, "Texture filtering: pixel keeps texels blocky, smooth blends them, project uses the project's setting."),
        (Particles3D, "lit") => p(&[], None, "Lights and shade touch them, like any surface. Off: drawn at their own colour, bright in the dark (fire, sparks, magic)."),
        (_, "lit") => p(&[], None, "Darkened by 2D lighting. Off: always full brightness, for glowing things and HUD-like sprites. (It still draws in its own place among the others.)"),
        (Object2D, "y_sort") => p(&[], None, "What's directly in it draws in order of how far down the screen each one is (lower on top), for top-down and isometric games: walk behind a tree and in front of it. Their z still counts first."),
        (_, "modulate") => p(&[], None, "A color multiplied into this object and everything under it (alpha fades the whole group)."),
        (_, "sides") => p(&["auto", "front", "both"], None, "Which faces draw: front only, both (thin things like leaves and paper), or auto (planes both, solids front)."),
        (_, "emissive") => p(&[], Some((0.0, 10.0)), "How much it glows on its own, without light (works with bloom)."),
        (_, "emissive_color") => p(&[], None, "The color of its glow."),
        (_, "rim") => p(&[], Some((0.0, 4.0)), "Light around its edges as seen from the camera: a soft outline or backlight."),
        (_, "rim_color") => p(&[], None, "The color of the rim light."),
        (_, "alpha_cut") => p(&[], Some((0.0, 1.0)), "Texels less opaque than this become holes (fences, leaves). 0 keeps everything."),
        (_, "on_top") => p(&[], None, "Drawn over everything else, ignoring what's in front (markers, held weapons, x-ray)."),
        (_, "fog") => p(&[], None, "Fog from the Environment covers it (off for things that should stay clear, like a sun or UI in 3D)."),
        (_, "receive_shadows") => p(&[], None, "Other things' shadows fall on it."),
        (_, "cast_shadows") => p(&[], None, "It casts a shadow from the sun."),
        (_, "draw_distance") => p(&[], Some((0.0, 1000.0)), "Not drawn when further than this from the camera, in metres (0 = always drawn). Saves time on small far things."),
        (_, "uv_offset_x") | (_, "uv_offset_y") => p(&[], None, "Shifts the texture across the surface, in repeats."),
        (_, "uv_scroll_x") | (_, "uv_scroll_y") => p(&[], Some((-10.0, 10.0)), "Slides the texture across the surface, in repeats per second (water, conveyor belts)."),
        (Mesh3D, "mesh") => p(&["cube", "sphere", "plane", "quad", "terrain"], None, "A built-in shape (terrain: ground shaped by its heightmap), or a model file: .glb, .gltf, .fbx, .dae, .obj, .3ds, .stl, .ply, .vox, or a Source game's .mdl or .bsp map (drop one from the assets, yours or a mounted game's)."),
        (Mesh3D, k) if k.starts_with("face_") => p(&[], None, "A texture for just this face of a cube (empty: the mesh's texture)."),
        (Mesh3D, k) if k.starts_with("hide_") => p(&[], None, "Don't draw this face of a cube."),
        (Sprite2D, "video") => p(&[], None, "An .mp4 video shown as the picture, with its sound (on Windows any .mp4 Windows plays; elsewhere H.264 without B-frames). on_video_end() when it finishes."),
        (Sprite2D, "video_playing") => p(&[], None, "Playing (off: paused where it is). Goes off by itself at the end; turning it on again plays it from the start."),
        (Sprite2D, "video_loop") => p(&[], None, "Starts over at the end, forever."),
        (Sprite2D, "video_volume") => p(&[], Some((0.0, 1.0)), "How loud its sound is."),
        (Sprite2D, "part") => p(&[], None, "A named part of the picture to show instead of all of it (parts are made with the Sprite editor's Slice tool). In a sheet of frames, that part of the frame it's on. A part with nine-slice edges is nine-sliced (unless Slice is set). Empty: the whole picture."),
        (Sprite2D, "slice") => p(&[], Some((0.0, 512.0)), "Nine-slice: this many of the picture's pixels on each side keep their size when the sprite is stretched (sharp corners and borders for panels and frames). 0 stretches it all."),
        (_, "uv_scale_x") | (_, "uv_scale_y") => p(&[], None, "How many times the texture repeats across the surface."),
        (_, "unlit") => p(&[], None, "Ignores lights: drawn at its plain color."),
        (_, "specular") if kind == Light3D => p(&[], Some((0.0, 4.0)), "Strength of the shiny highlights this light makes."),
        (_, "specular") => p(&[], Some((0.0, 1.0)), "How shiny it is: 0 matte, 1 glossy."),
        (_, "normal_map") => p(&[], None, "A normal-map texture that gives the surface bumps and grooves."),
        (_, "roughness_map") => p(&[], None, "A greyscale texture of how rough each spot is: white rough (no shine), black glossy. Scales `specular` and blurs reflections. Off when empty."),
        (_, "roughness_strength") => p(&[], Some((0.0, 1.0)), "How much the roughness map counts (0: not at all)."),
        (_, "metallic") => p(&[], Some((0.0, 1.0)), "How much it's metal: metal reflects in its own color and has little plain color of its own. 0: not metal."),
        (_, "metallic_map") => p(&[], None, "A greyscale texture of which spots are metal (white) and which aren't (black). Multiplies `metallic` (set that to 1 to use the map as it is)."),
        (_, "reflect") => p(&[], Some((0.0, 1.0)), "How much it reflects the sky (the Environment's sky texture, or its colors): 0 none, 1 a mirror. Stronger at glancing angles."),
        (_, "reflect_blur") => p(&[], Some((0.0, 1.0)), "How blurry the reflection is: 0 sharp, 1 very soft (the roughness map adds to it)."),
        (_, "height_map") => p(&[], None, "A greyscale texture of how high each spot is (white high): the surface looks truly raised and sunken as you move around it (parallax). Off when empty."),
        (_, "height_scale") => p(&[], Some((0.0, 0.3)), "How deep the height map goes, as a part of the texture's size (0.05 is a little; 0.15 a lot)."),
        (_, "height_invert") => p(&[], None, "The height map's dark spots are the high ones (some maps are made that way)."),
        (_, "ao_map") => p(&[], None, "An ambient-occlusion texture: darker where light hardly gets in (cracks, corners). Off when empty."),
        (_, "ao_strength") => p(&[], Some((0.0, 1.0)), "How dark the ambient-occlusion map makes its dark spots."),
        (_, "model_maps") => p(&[], None, "Models: use their own material maps (normal, roughness, metal, occlusion), where these settings leave them empty."),
        (_, "heightmap") => p(&[], None, "Terrain: a greyscale picture of the ground's height, white highest. The mesh's scale is its size: x and z across, y the height of white."),
        (_, "terrain_detail") => p(&[], Some((8.0, 1024.0)), "Terrain: squares along each side (more: smoother hills, more to draw). Up to 1024."),
        (_, "shader") => p(&[], None, "A .wgsl file with a custom material function (see docs/SHADERS.md)."),
        (ScrollBox, "color") => p(&[], None, "Its background (clear by default: put it on a Panel, or give it a color)."),
        (_, "color") => p(&[], None, "Its color (multiplies the texture, if there is one)."),
        (_, "texture") => p(&[], None, "An image file. Drag one in from the Assets panel."),
        (_, "layer") if kind.is_2d() && !matches!(kind, Body2D | Collider2D) => p(&[], None, "Drawing order: higher layers draw on top. Added to the object's z (Position), which does the same and carries to its children."),
        (_, "anchored") => p(&[], None, "Sticks to the window's edge its anchor names (top_left: the top-left corner, bottom: the bottom edge, center: the middle), so it stays there on wider or taller screens and phones (scale mode expand). Off: it stays in the game's own window-sized box, in the middle. What's under it comes along."),
        (_, "anchor") => p(ANCHOR, None, "Its origin: which point of it sits at its position. top_left puts its top-left corner there, top the middle of its top edge, center its middle, bottom_right its bottom-right corner."),
        // ---- layout and the other UI ----
        (Row, "align") => p(&["top", "center", "bottom"], None, "How objects of different heights line up in the row."),
        (Column | ScrollBox, "align") => p(&["left", "center", "right"], None, "How objects of different widths line up in the column."),
        (_, "spacing") => p(&[], Some((0.0, 64.0)), "The gap between the objects it places, in pixels."),
        (_, "padding") => p(&[], Some((0.0, 64.0)), "Space kept free inside its edges, in pixels."),
        (Grid, "columns") => p(&[], Some((1.0, 12.0)), "How many objects go across before the next row starts."),
        (ScrollBox, "scroll") => p(&[], None, "How far down it's scrolled, in pixels (live: set it to scroll from a script)."),
        (ScrollBox, "bar_color") => p(&[], None, "The scroll bar's color (it shows when there's more than fits)."),
        (Checkbox, "checked") => p(&[], None, "Whether it's ticked (live: clicking it changes this and runs on_toggled)."),
        (Checkbox, "check_color") => p(&[], None, "The tick's color."),
        (Slider, "value") => p(&[], None, "Where the handle is, between min and max (live: dragging it changes this and runs on_value_changed)."),
        (Slider, "min") | (Slider, "max") => p(&[], None, "The lowest and highest value."),
        (Slider, "step") => p(&[], None, "The value moves in steps of this (1 = whole numbers; 0 = smoothly)."),
        (_, "disabled") => p(&[], None, "Greyed out and can't be used."),
        // ---- timers ----
        (Timer, "wait_time") => p(&[], Some((0.0, 60.0)), "Seconds it counts down from."),
        (Timer, "running") => p(&[], None, "Counting down (from the start of the game when on). Turning it off pauses it; PLAY(timer) starts it over, STOP(timer) stops it."),
        (Timer, "repeat") => p(&[], None, "Starts over each time it reaches zero; off, it stops after once."),
        (Timer, "time_left") => p(&[], None, "Seconds left (live)."),
        (_, "align") => p(&["left", "center", "right"], None, "How the text lines up."),
        // ---- lights ----
        (Light3D, "type") => p(&["directional", "point", "spot"], None, "directional: sunlight from one direction everywhere; point: a bulb shining all ways; spot: a cone (a flashlight)."),
        (Light3D, "energy") => p(&[], Some((0.0, 16.0)), "Brightness."),
        (Light3D, "range") => p(&[], Some((0.0, 200.0)), "Point and spot lights: how far the light reaches, in metres."),
        (Light3D, "angle") => p(&[], Some((1.0, 89.0)), "Spot lights: half the cone's width, in degrees."),
        (Light3D, "softness") => p(&[], Some((0.0, 1.0)), "Spot lights: how soft the cone's edge is."),
        (Light3D, "falloff") => p(&[], Some((0.1, 8.0)), "How quickly light fades toward the range: 1 even, 2 natural, higher stays bright then drops."),
        (Light3D, "shadows") => p(&[], None, "Casts shadows (the first directional light with this on is the shadow sun)."),
        (Light3D, "shadow_strength") => p(&[], Some((0.0, 1.0)), "How dark its shadows are: 1 full, 0.5 half."),
        (Light3D, "shadow_bias") => p(&[], Some((-1.0, 0.05)), "Its own shadow bias (below 0 uses the project's). Raise it if surfaces get speckled shadows."),
        (Canvas2D, "width") => p(&[], None, "How many pixels across its picture is (what's drawn into it keeps these pixels)."),
        (Canvas2D, "height") => p(&[], None, "How many pixels tall its picture is."),
        (Canvas2D, "clear_color") => p(&[], None, "What it starts as, and what CLEAR_CANVAS fills it with when no color is given (see-through by default)."),
        (Light2D, "energy") => p(&[], Some((0.0, 8.0)), "Brightness."),
        (Light2D, "radius") => p(&[], None, "How far the light reaches, in pixels."),
        // ---- environment ----
        (Environment, "sky_energy") => p(&[], Some((0.0, 4.0)), "Sky brightness."),
        (Environment, "ambient_energy") => p(&[], Some((0.0, 4.0)), "How much ambient light fills the shadows."),
        (Environment, "fog_mode") => p(&["linear", "exp"], None, "linear: clear until fog_start, solid at fog_end. exp: thickens with distance by fog_density."),
        (Environment, "fog_density") => p(&[], Some((0.0, 0.5)), "exp fog: how thick it is."),
        (Environment, "fog_start") | (Environment, "fog_end") => p(&[], None, "linear fog: where it starts and where it's solid, in metres (end above start turns it on)."),
        (Environment, "shadow_distance") => p(&[], Some((2.0, 500.0)), "How far from the camera shadows reach, in metres. Shorter is sharper."),
        (Environment, "shadow_split") => p(&[], Some((0.02, 0.95)), "How much of the shadow distance gets the sharp near shadows."),
        (Environment, "bloom") => p(&[], Some((0.0, 4.0)), "Glow around bright things (0 = off)."),
        (Environment, "bloom_threshold") => p(&[], Some((0.0, 1.0)), "How bright something must be to glow."),
        (Environment, "exposure") => p(&[], Some((0.0, 8.0)), "Brightness of the light (multiplies the project's exposure)."),
        (Environment, "contrast") | (Environment, "saturation") => p(&[], Some((0.0, 3.0)), "Multiplies the project's setting (1 = unchanged)."),
        (Environment, "tint") => p(&[], None, "Multiplies the whole picture by a color while this Environment is used."),
        (Environment, "vignette") => p(&[], Some((0.0, 1.0)), "Darkens the screen's corners (added to the project's)."),
        // ---- cameras ----
        (Camera3D, "fov") => p(&[], Some((10.0, 150.0)), "Field of view, in degrees (wider sees more, looks faster)."),
        (Camera3D, "ortho") => p(&[], None, "No perspective: far things are as big as near ones (strategy and puzzle views)."),
        (Camera3D, "ortho_size") => p(&[], Some((0.1, 200.0)), "With ortho: how many metres tall the view is."),
        (Camera2D, "ambient") => p(&[], None, "The dark that 2D lights shine through (white = no 2D lighting)."),
        // ---- bodies ----
        (Body2D | Body3D, "body") => p(&["dynamic", "static", "kinematic"], None, "dynamic falls and bounces; static never moves (walls); kinematic is moved by scripts with MOVE (characters)."),
        (Body2D, "shape") => p(&["box", "circle", "capsule"], None, "Its collision shape."),
        (Body3D, "shape") => p(&["box", "sphere", "capsule", "hull"], None, "Its collision shape (hull: wraps the model of a Mesh3D under it)."),
        (Body2D | Body3D, "mass") => p(&[], Some((0.0, 1000.0)), "Its mass (0 = worked out from its size and density)."),
        (Body2D | Body3D, "density") => p(&[], None, "Mass per size, used when mass is 0."),
        (Body2D | Body3D, "friction") => p(&[], Some((0.0, 2.0)), "How much it grips what it slides on."),
        (Body2D | Body3D, "bounce") => p(&[], Some((0.0, 1.0)), "How bouncy it is: 0 thud, 1 bounces back as high."),
        (Body2D | Body3D, "gravity_scale") => p(&[], Some((-2.0, 4.0)), "Multiplies gravity for this body (0 floats, negative rises)."),
        (Body2D | Body3D, "linear_damping") => p(&[], Some((0.0, 20.0)), "Slows its movement over time, like air or water."),
        (Body2D, "joint") => p(&["none", "hinge", "spring", "rope", "weld"], None, "Ties it to a point: hinge turns around it (doors, wheels, pendulums), spring pulls toward it and bounces, rope can't go further than joint_length from it, weld holds it there as if glued. The point is fixed in the world, or to the joint_to body."),
        (Body3D, "joint") => p(&["none", "hinge", "ball", "spring", "rope", "weld"], None, "Ties it to a point: hinge turns around it on one axis (doors, wheels), ball turns every way around it (a swinging lamp, a chain link), spring pulls toward it and bounces, rope can't go further than joint_length from it, weld holds it there as if glued. The point is fixed in the world, or to the joint_to body."),
        (Body3D, "joint_to") => p(&[], None, "The body the joint ties it to, by name or path like ../Car (empty: a fixed point in the world)."),
        (Body3D, "joint_x") | (Body3D, "joint_y") | (Body3D, "joint_z") => p(&[], None, "Where the joint point is from this body's middle when the game starts (metres; y is up). A rope or spring with joint_y 2 hangs it 2 below a point."),
        (Body3D, "joint_axis") => p(&["x", "y", "z"], None, "The axis a hinge turns around, the body's own: y for a door, x or z for a wheel."),
        (Body3D, "joint_length") => p(&[], Some((0.0, 1000.0)), "A spring's resting length, or how long a rope is (metres); 0: as far as the joint point starts from its middle."),
        (Body3D, "joint_stiffness") => p(&[], Some((0.0, 500.0)), "How hard a spring pulls back."),
        (Body3D, "joint_damping") => p(&[], Some((0.0, 20.0)), "How quickly a spring's bouncing dies down."),
        (Body2D, "joint_to") => p(&[], None, "The body the joint ties it to, by name or path like ../Cart (empty: a fixed point in the world)."),
        (Body2D, "joint_x") => p(&[], None, "Where the joint point is across, from this body's middle when the game starts (pixels)."),
        (Body2D, "joint_y") => p(&[], None, "Where the joint point is down, from this body's middle when the game starts (pixels). A rope or spring with joint_y -100 hangs it 100 below a point."),
        (Body2D, "joint_length") => p(&[], Some((0.0, 2000.0)), "A spring's resting length, or how long a rope is (pixels); 0: as far as the joint point starts from its middle."),
        (Body2D, "joint_stiffness") => p(&[], Some((0.0, 500.0)), "How hard a spring pulls back."),
        (Body2D, "joint_damping") => p(&[], Some((0.0, 20.0)), "How quickly a spring's bouncing dies down."),
        (Body2D, "one_way") => p(&[], None, "A one-way platform: solid only to what lands on it from above (its own up, if it's turned); things pass up and sideways through it."),
        (Body2D | Body3D, "angular_damping") => p(&[], Some((0.0, 20.0)), "Slows its spinning over time."),
        (Body2D | Body3D, "ccd") => p(&["project", "on", "off"], None, "Continuous collision, so it can't pass through thin walls when fast (project: the project's setting)."),
        (Body2D | Body3D, "can_sleep") => p(&[], None, "May go to sleep when still (cheaper). Off keeps it always awake."),
        (Body2D | Body3D, "enabled") => p(&[], None, "Off takes it out of physics entirely (no falling, no collisions) until turned back on."),
        (Body2D | Body3D, "fixed_rotation") => p(&[], None, "Never rotates from collisions."),
        (Body2D | Body3D, "lock_x") | (Body2D | Body3D, "lock_y") | (Body3D, "lock_z") => p(&[], None, "Never moves along this axis (a body sliding on a rail, a 2.5D game)."),
        (Body2D, "spin") => p(&[], None, "How fast it spins, degrees per second (live: set it to spin the body)."),
        (Body3D, "spin_x") | (Body3D, "spin_y") | (Body3D, "spin_z") => p(&[], None, "How fast it spins around this axis, degrees per second (live)."),
        (Body2D | Body3D, "vx") | (Body2D | Body3D, "vy") | (Body3D, "vz") => p(&[], None, "Its velocity (live: set it to push the body)."),
        (Body2D | Body3D, "on_floor") => p(&[], None, "TRUE while it rests on something (read it from scripts)."),
        (Collider2D, "shape") => p(&["box", "circle", "capsule", "polygon"], None, "The area's shape: box (width x height), circle (radius), capsule (height tall, radius round; turn it to lie down) or polygon (its points)."),
        (Collider2D, "points") => p(&[], None, "A polygon's corners in order, in pixels from the top-left of its width x height box: \"16,0 32,32 0,32\". It can be any outline (dents too). Fewer than 3: a triangle filling the box. Only used when shape is polygon. In the view, drag a selected polygon's corners, drag the dot in an edge's middle to add a corner, double-click a corner to take it away."),
        (Collider3D, "shape") => p(&["box", "sphere", "capsule", "cylinder"], None, "The area's shape: box (width x height x depth), sphere (radius), capsule or cylinder (height tall, radius round, standing up)."),
        // ---- size and text, shared ----
        (Panel, "radius") => p(&[], Some((0.0, 64.0)), "How round its corners are, in pixels (0: square)."),
        (Body2D, "radius") | (Body3D, "radius") | (Collider2D, "radius") | (Collider3D, "radius") => p(&[], None, "The circle's, sphere's, capsule's or cylinder's radius (2D in pixels, 3D in metres)."),
        (Body3D, "depth") | (Collider3D, "depth") => p(&[], None, "The box's size front to back, in metres."),
        (Label, "width") => p(&[], None, "How wide it is, in pixels: its lines wrap to fit, and align centers or right-aligns them in it. 0: as wide as its text (no wrapping)."),
        (_, "width") if kind.is_2d() => p(&[], None, "How wide it is, in pixels."),
        (_, "height") if kind.is_2d() => p(&[], None, "How tall it is, in pixels."),
        (_, "width") => p(&[], None, "How wide it is, in metres."),
        (_, "height") => p(&[], None, "How tall it is, in metres."),
        (_, "text") => p(&[], None, "The words it shows. Scripts set it like any property: SET(\"Score\", \"text\", \"Score: \" + score)."),
        (TextInput, "placeholder") => p(&[], None, "Grey words shown while it's empty, saying what to type."),
        (_, "font") => p(&[], None, "A font file (.ttf or .otf; drop one from the assets), or empty for the project's font."),
        (Particles2D, "size") | (Particles3D, "size") => p(&[], None, "How big each particle starts (2D in pixels, 3D in metres)."),
        (_, "size") => p(&[], Some((4.0, 96.0)), "The text's size."),
        (_, "text_color") => p(&[], None, "The color of its words."),
        (Label2D, "outline_color") => p(&[], None, "The color of the outline around the letters (see outline)."),
        (Panel, "border") => p(&[], Some((0.0, 16.0)), "A border this many pixels wide around its edge (0: none), in border_color."),
        (Panel, "border_color") => p(&[], None, "The color of its border."),
        (_, "back_color") => p(&[], None, "The color of the empty part of the bar."),
        (ProgressBar, "value") => p(&[], None, "How full the bar is, from 0 to max (live: set it from a script)."),
        (ProgressBar, "max") => p(&[], None, "The value that fills the bar."),
        (_, "slice") => p(&[], Some((0.0, 512.0)), "Nine-slice: this many of the picture's pixels on each side keep their size when it's stretched (sharp corners and borders). 0 stretches it all."),
        // ---- sprites and animation ----
        (Sprite2D, "flip_h") => p(&[], None, "Drawn mirrored left to right (a character facing the other way)."),
        (Sprite2D, "flip_v") => p(&[], None, "Drawn upside down."),
        (Sprite2D, "hframes") | (Sprite2D, "vframes") => p(&[], None, "The texture is a sprite sheet of this many frames across / down; frame picks which one shows."),
        (Sprite2D, "frame") => p(&[], None, "Which frame of the sprite sheet shows, counting from 0 across then down (live: animations change it)."),
        (Sprite2D, "animations") => p(&[], None, "Named animations of the sheet's frames: idle=0; walk=1-4; jump=5,6,7. ANIMATE(self, \"walk\") or the animation property plays one."),
        (Sprite2D, "animation") => p(&[], None, "The animation playing (a name from animations), empty for none."),
        (Mesh3D, "animation") => p(&[], None, "The model's animation playing (one of its own, by name), empty for none."),
        (Sprite2D, "anim_fps") => p(&[], Some((0.0, 60.0)), "Frames a second for its animations."),
        (_, "anim_loop") => p(&[], None, "Animations start over at the end. Off: they stop on the last frame."),
        (Mesh3D, "anim_speed") => p(&[], Some((0.0, 4.0)), "How fast the model's animation plays: 1 as made, 0.5 half speed."),
        (Mesh3D, "anim_time") => p(&[], None, "How far into the animation it is, in seconds (live)."),
        (Mesh3D, "anim_blend") => p(&[], Some((0.0, 2.0)), "Seconds one animation takes to blend into the next when it changes (0: switches at once)."),
        (_, "parallax_x") | (_, "parallax_y") => p(&[], Some((0.0, 2.0)), "How much it moves with the camera: 1 normally, less for far backgrounds (0 stays put on screen), more for near foregrounds."),
        (Sprite2D, "repeat_x") => p(&[], None, "The picture repeats left and right forever (endless skies, floors)."),
        (Sprite2D, "repeat_y") => p(&[], None, "The picture repeats up and down forever."),
        (Sprite3D, "billboard") => p(&[], None, "Always turns to face the camera (trees, signs, sprites in a 3D world). Off: it keeps its own rotation."),
        // ---- 3D models ----
        (Mesh3D, "collision") => p(&[], None, "Solid: bodies and the player stop at its shape (floors, walls, a whole map). It never moves."),
        (Mesh3D, "map_props") => p(&[], None, "A Source game's .bsp map: its physics props (crates, barrels) come in as bodies that fall and get knocked about. Off: they're left out."),
        // ---- tile maps ----
        (TileMap2D, "tileset") => p(&[], None, "A picture of the tiles side by side, each tile_width × tile_height pixels; ids count from 0 across then down."),
        (TileMap2D, "tile_width") | (TileMap2D, "tile_height") => p(&[], None, "The size of one tile, in pixels (in the tileset and on the map)."),
        (TileMap2D, "tiles") => p(&[], None, "The map: rows of tile ids, a comma between cells and a line per row (-1 or . for empty). Paint it in the blueprint view instead of typing it."),
        (TileMap2D, "autotile") => p(&["off", "simple", "complex"], None, "Tiles pick themselves by what's around them, so edges and corners come out right as you paint. simple: one type of tile that looks at its 4 sides. complex: several types (walls, grass, sand...), each looking at 4 or 8 sides, with tiles of their own where two touch."),
        (TileMap2D, "terrains") => p(&[], None, "The autotile types and which tile each case shows, as text. Set them up under Tiles instead of typing it."),
        (TileMap2D, "solid") => p(&[], None, "Its tiles are walls: bodies and MOVE stop at them."),
        (TileMap2D, "solid_tiles") => p(&[], None, "Which tiles are walls: ids like 1,2,5-9, or autotile types by name, like wall (empty: every tile)."),
        (TileMap2D, "ramps_up") => p(&[], None, "Tile ids that are ramps going up to the right, like 4,6: solid only below the slant, so bodies walk up them."),
        (TileMap2D, "one_way_tiles") => p(&[], None, "Tile ids that are platforms, like 8-9: solid only to what lands on them from above, so you can jump up through them."),
        (TileMap2D, "ramps_down") => p(&[], None, "Tile ids that are ramps going down to the right, like 5,7: solid only below the slant."),
        // ---- cameras ----
        (_, "current") => p(&[], None, "The camera the game looks through (when several are on, the first in the blueprint)."),
        (Camera2D, "zoom") => p(&[], Some((0.1, 8.0)), "How close it looks: 2 shows everything twice as big, 0.5 shows more of the world."),
        (Camera2D, "smoothing") => p(&[], Some((0.0, 20.0)), "Follows its object smoothly instead of exactly: higher catches up faster (0: exactly)."),
        (Camera2D, "limits") => p(&[], None, "Keeps the view inside limit_left, limit_top, limit_right and limit_bottom (the edges of the level)."),
        (Camera2D, "limit_left") | (Camera2D, "limit_top") | (Camera2D, "limit_right") | (Camera2D, "limit_bottom") => p(&[], None, "An edge of the level, in pixels: with limits on, the view never shows past it."),
        (Camera3D, "near") => p(&[], None, "Nothing closer than this (in metres) is drawn. Too small makes far surfaces flicker."),
        (Camera3D, "far") => p(&[], None, "Nothing further than this (in metres) is drawn."),
        // ---- sky ----
        (Environment, "sky_top") => p(&[], None, "The sky's color straight up."),
        (Environment, "sky_horizon") => p(&[], None, "The sky's color at the horizon."),
        (Environment, "ground") => p(&[], None, "The color below the horizon."),
        (Environment, "sky_texture") => p(&[], None, "A panorama picture (twice as wide as tall) for the sky instead of its colors; shiny things reflect it."),
        (Environment, "ambient") => p(&[], None, "The light everything gets even where no light reaches (the color of the shadows)."),
        (Environment, "fog_color") => p(&[], None, "The fog's color (usually close to the sky's horizon)."),
        // ---- particles ----
        (_, "emitting") => p(&[], None, "Making new particles (off: the ones out there finish, no new ones come)."),
        (_, "rate") => p(&[], Some((0.0, 500.0)), "New particles each second."),
        (_, "lifetime") => p(&[], Some((0.05, 10.0)), "How many seconds each particle lives."),
        (Particles2D, "speed") | (Particles3D, "speed") => p(&[], None, "How fast particles start, in pixels (2D) or metres (3D) per second."),
        (_, "speed_random") => p(&[], Some((0.0, 1.0)), "Particles are up to this much slower at random (0.3: between 70% and 100% of speed)."),
        (Particles2D, "direction") => p(&[], None, "Which way they fly, in degrees: -90 up, 90 down, 0 right."),
        (Particles3D, "direction_x") | (Particles3D, "direction_y") | (Particles3D, "direction_z") => p(&[], None, "Which way they fly: a direction (0, 1, 0 is up)."),
        (_, "spread") => p(&[], Some((0.0, 180.0)), "How far from the direction a particle may fly, in degrees either side (180: every way)."),
        (_, "gravity") => p(&[], None, "Pulls particles along as they fly, in pixels (2D, along gravity_direction) or metres (3D, downward: negative falls) per second each second."),
        (_, "size_end") => p(&[], None, "How big each particle is when it dies (it grows or shrinks to it)."),
        (_, "color_end") => p(&[], None, "The color each particle fades to by the end of its life (alpha 0 fades it out)."),
        (Particles2D, "spin") => p(&[], None, "How fast each particle turns, in degrees per second."),
        (_, "area") => p(&[], None, "Particles start anywhere within a circle (2D, pixels) or sphere (3D, metres) this big around the emitter (0: at its middle)."),
        (Particles3D, "glow") => p(&[], None, "Particles glow: bright enough to light up with bloom. (Whether lights and the dark touch them is lit.)"),
        // ---- sound and animation players ----
        (Sound, "stream") => p(&[], None, "The sound file: .wav, .ogg, .mp3, .flac and most others, or tracker music (.mod, .xm, .it, .s3m)."),
        (Sound, "playing") => p(&[], None, "Playing now (live: set it to play or stop, or use PLAY and STOP)."),
        (Sound, "autoplay") => p(&[], None, "Starts playing when the game (or this blueprint) starts."),
        (Animator, "autoplay") => p(&[], None, "A clip to play when the game starts (empty: none until a script plays one)."),
        (Sound, "loop") => p(&[], None, "Starts over at the end (music, engine hums)."),
        (Sound, "volume") => p(&[], Some((0.0, 2.0)), "How loud: 1 as recorded, 0 silent."),
        (Sound, "pitch") => p(&[], Some((0.25, 4.0)), "Playback speed and pitch: 2 an octave higher and twice as fast, 0.5 lower and slower."),
        (Sound, "pan") => p(&[], Some((-1.0, 1.0)), "Left (-1) or right (1) speaker, 0 both."),
        (Sound, "spatial") => p(&[], None, "Quieter the further it is from the camera (or listener), and in the speaker on its side."),
        (Sound, "range") => p(&[], None, "With spatial on: how far away it can still be heard (0: 1000 pixels in 2D, 25 metres in 3D)."),
        (Sound, "echo") => p(&[], Some((0.0, 1.0)), "An echo this loud (0: none), for caves and halls. Set before the sound starts."),
        (Sound, "echo_delay") => p(&[], Some((0.02, 1.0)), "Seconds before the echo comes back."),
        (Animator, "clips") => p(&[], None, "The clips file (.janim) with its animations, made in the Timeline."),
        (Animator, "speed") => p(&[], Some((0.0, 4.0)), "How fast its clips play: 1 as made."),
        (_, "layer") | (_, "mask") => p(&[], None, "Collision layers by name, comma separated: layer is what it is, mask is what it hits (empty = default / everything)."),
        _ => p(&[], None, ""),
    }
}

/// The Inspector sections of a kind, in order (Main first).
pub fn groups(kind: ObjectKind) -> Vec<&'static str> {
    let mut out = vec!["Main"];
    for (k, _) in kind.default_props() {
        let g = group(kind, k);
        if !out.contains(&g) {
            out.push(g);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::ALL_KINDS;

    #[test]
    fn choices_include_the_default() {
        for &k in ALL_KINDS {
            for (name, v) in k.default_props() {
                let i = info(k, name);
                if !i.choices.is_empty() {
                    let d = v.as_str().unwrap_or("");
                    assert!(i.choices.contains(&d), "{:?}.{} default {:?} not in {:?}", k, name, d, i.choices);
                }
            }
        }
        assert_eq!(info(ObjectKind::Mesh3D, "rim").group, "Look");
        assert_eq!(groups(ObjectKind::Body3D)[0], "Main");
    }
}

