//! Node shaders (.jshader): boxes joined by wires that make a shader without writing WGSL. A
//! file is a graph for one place a shader goes (a Sprite2D's `shader`, the full-screen
//! `post_shader`, a Mesh3D's `shader`); the renderer turns it into WGSL (`to_wgsl`) the same way
//! it reads a .wgsl file, so a .jshader goes wherever a .wgsl does.

use serde::{Deserialize, Serialize};

pub const EXT: &str = ".jshader";

pub fn is_graph(path: &str) -> bool {
    path.ends_with(EXT)
}

/// Where the shader goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    /// A Sprite2D's (or DRAW_SPRITE's) shader: fn sprite.
    #[default]
    Sprite,
    /// Over the whole finished picture: fn post.
    Post,
    /// A Mesh3D's surface: fn material.
    Material,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Sprite, Kind::Post, Kind::Material];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Sprite => "Sprite",
            Kind::Post => "Full screen",
            Kind::Material => "3D material",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Node {
    pub id: u32,
    /// Which box it is (an OPS name).
    pub op: String,
    pub x: f32,
    pub y: f32,
    /// Numbers typed into its inputs that have no wire (by input), and a constant's value.
    pub values: Vec<[f32; 4]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub from: u32,
    pub out: usize,
    pub to: u32,
    pub input: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Graph {
    pub kind: Kind,
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
}

/// A value's type: 1 to 4 numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum T {
    F,
    V2,
    V3,
    V4,
}

impl T {
    pub fn wgsl(self) -> &'static str {
        match self {
            T::F => "f32",
            T::V2 => "vec2<f32>",
            T::V3 => "vec3<f32>",
            T::V4 => "vec4<f32>",
        }
    }

    pub fn dims(self) -> usize {
        self as usize + 1
    }

    /// What it's called on a box (Number, Vector...).
    pub fn label(self) -> &'static str {
        match self {
            T::F => "number",
            T::V2 => "2 numbers",
            T::V3 => "3 numbers",
            T::V4 => "color / 4 numbers",
        }
    }
}

/// An input's type: fixed, or the box's own (the widest of what's wired into its own inputs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum In {
    Is(T),
    Any,
}

/// What an input is when nothing's wired in: numbers, or one of the shader's own values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Def {
    N([f32; 4]),
    /// A name in the shader (uv, base...).
    Expr(&'static str),
}

pub struct Op {
    pub name: &'static str,
    pub group: &'static str,
    pub help: &'static str,
    pub inputs: &'static [(&'static str, In, Def)],
    /// Outputs: name, type (None: the box's own) and code ($0, $1... its inputs; $T its type;
    /// $v its value).
    pub outputs: &'static [(&'static str, Option<T>, &'static str)],
    /// A constant: how many numbers it holds (typed on the box).
    pub constant: usize,
}

const fn n(v: f32) -> Def {
    Def::N([v, v, v, v])
}

const Z: Def = Def::N([0.0; 4]);
const ONE: Def = Def::N([1.0; 4]);
const UV: Def = Def::Expr("uv");
const A: In = In::Any;
const F: In = In::Is(T::F);
const V2: In = In::Is(T::V2);
const V3: In = In::Is(T::V3);
const V4: In = In::Is(T::V4);

macro_rules! op {
    ($name:expr, $group:expr, $help:expr, [$($i:expr),*], [$($o:expr),*]) => {
        Op { name: $name, group: $group, help: $help, inputs: &[$($i),*], outputs: &[$($o),*], constant: 0 }
    };
}

pub const OUTPUT: &str = "Output";

pub const OPS: &[Op] = &[
    op!(OUTPUT, "Output", "What the shader gives: each pixel's color. A 3D material also takes light it gives off itself (emission, not darkened by shade) and which way its surface faces (normal, for the lighting)", [("color", V4, Def::Expr("base")), ("emission", V3, Z), ("normal", V3, Def::Expr("normal3"))], []),
    // What the shader is given.
    op!("Color in", "Input", "The pixel as it would be drawn (a sprite: its picture's pixel with its color and effects; full screen: the finished picture; 3D: the texture times the color)", [], [("color", Some(T::V4), "base"), ("alpha", Some(T::F), "base.a")]),
    op!("UV", "Input", "Where in the picture this pixel is, 0 to 1 (0, 0 the top-left)", [], [("uv", Some(T::V2), "uv"), ("u", Some(T::F), "uv.x"), ("v", Some(T::F), "uv.y")]),
    op!("Position", "Input", "Where this pixel is in the world (2D: pixels; 3D: metres; full screen: the UV)", [], [("xyz", Some(T::V3), "world3"), ("xy", Some(T::V2), "world3.xy")]),
    op!("Normal", "Input", "Which way the surface faces (3D materials; others face the camera)", [], [("normal", Some(T::V3), "normal3")]),
    op!("Time", "Input", "Seconds since the game started", [], [("time", Some(T::F), "time")]),
    op!("Values", "Input", "The four numbers scripts set: a sprite's value_1 to value_4 (or DRAW_SPRITE's values), POST_SHADER's four", [], [("all", Some(T::V4), "values"), ("1", Some(T::F), "values.x"), ("2", Some(T::F), "values.y"), ("3", Some(T::F), "values.z"), ("4", Some(T::F), "values.w")]),
    op!("Picture", "Input", "The picture's color at a place (the sprite's own picture without its color; full screen: the finished picture; 3D: the texture)", [("uv", V2, UV)], [("color", Some(T::V4), "gx_tex($0)"), ("alpha", Some(T::F), "gx_tex($0).a")]),
    // Constants.
    Op { name: "Number", group: "Constant", help: "A number", inputs: &[], outputs: &[("value", Some(T::F), "$v")], constant: 1 },
    Op { name: "Vector 2", group: "Constant", help: "Two numbers (x, y)", inputs: &[], outputs: &[("value", Some(T::V2), "$v")], constant: 2 },
    Op { name: "Color", group: "Constant", help: "A color (with its alpha)", inputs: &[], outputs: &[("color", Some(T::V4), "$v")], constant: 4 },
    // Math: works on numbers and on colors, each part on its own.
    op!("Add", "Math", "a + b", [("a", A, Z), ("b", A, Z)], [("", None, "($0 + $1)")]),
    op!("Subtract", "Math", "a - b", [("a", A, Z), ("b", A, Z)], [("", None, "($0 - $1)")]),
    op!("Multiply", "Math", "a × b (a color times a color tints it)", [("a", A, ONE), ("b", A, ONE)], [("", None, "($0 * $1)")]),
    op!("Divide", "Math", "a ÷ b", [("a", A, ONE), ("b", A, ONE)], [("", None, "($0 / $1)")]),
    op!("Power", "Math", "a to the power b", [("a", A, ONE), ("b", A, ONE)], [("", None, "pow($0, $1)")]),
    op!("Min", "Math", "The smaller", [("a", A, Z), ("b", A, Z)], [("", None, "min($0, $1)")]),
    op!("Max", "Math", "The bigger", [("a", A, Z), ("b", A, Z)], [("", None, "max($0, $1)")]),
    op!("Mix", "Math", "From a (t = 0) to b (t = 1)", [("a", A, Z), ("b", A, ONE), ("t", F, n(0.5))], [("", None, "mix($0, $1, $2)")]),
    op!("Clamp", "Math", "Kept between min and max", [("x", A, Z), ("min", A, Z), ("max", A, ONE)], [("", None, "clamp($0, $1, $2)")]),
    op!("Saturate", "Math", "Kept between 0 and 1", [("x", A, Z)], [("", None, "clamp($0, $T(0.0), $T(1.0))")]),
    op!("One minus", "Math", "1 - x (turns a mask around)", [("x", A, Z)], [("", None, "($T(1.0) - $0)")]),
    op!("Negate", "Math", "-x", [("x", A, Z)], [("", None, "(-$0)")]),
    op!("Abs", "Math", "Without its sign", [("x", A, Z)], [("", None, "abs($0)")]),
    op!("Floor", "Math", "Down to a whole number", [("x", A, Z)], [("", None, "floor($0)")]),
    op!("Fract", "Math", "What's after the point (repeats 0 to 1)", [("x", A, Z)], [("", None, "fract($0)")]),
    op!("Sqrt", "Math", "Square root", [("x", A, ONE)], [("", None, "sqrt($0)")]),
    op!("Sin", "Math", "Sine (a wave from -1 to 1)", [("x", A, Z)], [("", None, "sin($0)")]),
    op!("Cos", "Math", "Cosine (a wave from -1 to 1)", [("x", A, Z)], [("", None, "cos($0)")]),
    op!("Step", "Math", "0 below the edge, 1 from it on", [("edge", A, n(0.5)), ("x", A, Z)], [("", None, "step($0, $1)")]),
    op!("Smoothstep", "Math", "0 below a, 1 above b, smooth between", [("a", A, Z), ("b", A, ONE), ("x", A, Z)], [("", None, "smoothstep($0, $1, $2)")]),
    op!("Remap", "Math", "A number from one range to another", [("x", F, Z), ("from min", F, Z), ("from max", F, ONE), ("to min", F, Z), ("to max", F, ONE)], [("", Some(T::F), "($3 + ($0 - $1) * ($4 - $3) / ($2 - $1))")]),
    op!("Length", "Math", "How long a vector is", [("v", A, Z)], [("", Some(T::F), "length($0)")]),
    op!("Distance", "Math", "How far apart two points are", [("a", A, Z), ("b", A, Z)], [("", Some(T::F), "distance($0, $1)")]),
    op!("Dot", "Math", "The dot product", [("a", A, Z), ("b", A, Z)], [("", Some(T::F), "dot($0, $1)")]),
    op!("Normalize", "Math", "The same direction, length 1", [("v", A, ONE)], [("", None, "normalize($0)")]),
    // Vectors.
    op!("Split", "Vector", "A color's (or vector's) parts", [("in", V4, Z)], [("r", Some(T::F), "$0.x"), ("g", Some(T::F), "$0.y"), ("b", Some(T::F), "$0.z"), ("a", Some(T::F), "$0.w")]),
    op!("Combine", "Vector", "A color from four numbers", [("r", F, Z), ("g", F, Z), ("b", F, Z), ("a", F, ONE)], [("color", Some(T::V4), "vec4<f32>($0, $1, $2, $3)"), ("xy", Some(T::V2), "vec2<f32>($0, $1)")]),
    // Colors.
    op!("Grayscale", "Color", "Gray, as bright as the color", [("color", V4, Def::Expr("base"))], [("color", Some(T::V4), "vec4<f32>(vec3<f32>(dot($0.rgb, vec3<f32>(0.299, 0.587, 0.114))), $0.a)")]),
    op!("Invert", "Color", "The opposite color (alpha kept)", [("color", V4, Def::Expr("base"))], [("color", Some(T::V4), "vec4<f32>(1.0 - $0.rgb, $0.a)")]),
    op!("Hue shift", "Color", "Turns the color around the color wheel (1 = once around)", [("color", V4, Def::Expr("base")), ("shift", F, n(0.25))], [("color", Some(T::V4), "gx_hue($0, $1)")]),
    op!("Set alpha", "Color", "The color with another alpha", [("color", V4, Def::Expr("base")), ("alpha", F, ONE)], [("color", Some(T::V4), "vec4<f32>($0.rgb, $1)")]),
    op!("Brightness", "Color", "Lighter (above 1) or darker (below 1)", [("color", V4, Def::Expr("base")), ("amount", F, n(1.5))], [("color", Some(T::V4), "vec4<f32>($0.rgb * $1, $0.a)")]),
    // Places in the picture.
    op!("Tiling and offset", "UV", "Repeats the picture (tiling) and moves it (offset)", [("uv", V2, UV), ("tiling", V2, ONE), ("offset", V2, Z)], [("uv", Some(T::V2), "($0 * $1 + $2)")]),
    op!("Scroll", "UV", "Moves the picture over time (speed: picture widths a second)", [("uv", V2, UV), ("speed", V2, Def::N([0.1, 0.0, 0.0, 0.0]))], [("uv", Some(T::V2), "fract($0 + $1 * time)")]),
    op!("Rotate", "UV", "Turns the picture around a point (angle in turns: 1 = all the way)", [("uv", V2, UV), ("center", V2, n(0.5)), ("angle", F, n(0.125))], [("uv", Some(T::V2), "gx_rotate($0, $1, $2)")]),
    op!("Wave", "UV", "Wobbles the picture side to side", [("uv", V2, UV), ("amount", F, n(0.01)), ("frequency", F, n(20.0)), ("speed", F, n(4.0))], [("uv", Some(T::V2), "($0 + vec2<f32>(sin($0.y * $2 + time * $3) * $1, 0.0))")]),
    op!("Pixelate", "UV", "Bigger, blockier pixels (cells across)", [("uv", V2, UV), ("cells", F, n(32.0))], [("uv", Some(T::V2), "((floor($0 * $1) + 0.5) / $1)")]),
    op!("Polar", "UV", "Distance from the center and angle (0 to 1) instead of x and y: for rings and swirls", [("uv", V2, UV), ("center", V2, n(0.5))], [("uv", Some(T::V2), "gx_polar($0, $1)")]),
    // Patterns.
    op!("Noise", "Pattern", "Smooth random clouds, 0 to 1 (scale: how many across)", [("uv", V2, UV), ("scale", F, n(8.0))], [("", Some(T::F), "gx_noise($0 * $1)")]),
    op!("Random", "Pattern", "A different random number, 0 to 1, for each place", [("uv", V2, UV)], [("", Some(T::F), "gx_hash($0)")]),
    op!("Circle", "Pattern", "1 inside a circle, 0 outside (soft at the edge)", [("uv", V2, UV), ("center", V2, n(0.5)), ("radius", F, n(0.3)), ("softness", F, n(0.01))], [("", Some(T::F), "(1.0 - smoothstep($2 - $3, $2 + $3, distance($0, $1)))")]),
    // 3D.
    op!("Camera", "3D", "Where the camera is, and the direction from this pixel toward it", [], [("position", Some(T::V3), "g.eye.xyz"), ("view", Some(T::V3), "normalize(g.eye.xyz - world3)")]),
    op!("Fresnel", "3D", "1 where the surface turns away from the camera (its edges), 0 facing it: for rims, glass and shields", [("normal", V3, Def::Expr("normal3")), ("power", F, n(3.0))], [("", Some(T::F), "pow(1.0 - clamp(dot(normalize($0), normalize(g.eye.xyz - world3)), 0.0, 1.0), $1)")]),
    op!("Noise 3D", "3D", "Smooth random clouds through space, 0 to 1 (scale: how many a metre), so they don't stretch on a surface", [("position", V3, Def::Expr("world3")), ("scale", F, n(2.0))], [("", Some(T::F), "gx_noise3($0 * $1)")]),
    op!("Triplanar", "3D", "The picture laid on from the three sides, by world position: no UVs needed (rocks, ground, walls)", [("scale", F, n(1.0)), ("sharpness", F, n(4.0))], [("color", Some(T::V4), "gx_triplanar(world3, normal3, $0, $1)")]),
    op!("Bump", "3D", "A surface direction (for Output's normal) that makes a height (like noise) look raised", [("height", F, Z), ("strength", F, n(1.0))], [("normal", Some(T::V3), "gx_bump(normal3, world3, $0, $1)")]),
    op!("Stripes", "Pattern", "0 and 1 in stripes across (count) and turned (angle in turns)", [("uv", V2, UV), ("count", F, n(8.0)), ("angle", F, Z)], [("", Some(T::F), "step(0.5, fract(dot($0, vec2<f32>(cos($2 * 6.2831853), sin($2 * 6.2831853))) * $1))")]),
];

/// In a box's typed-in values: "nothing typed here" (an earlier input's place, kept so a
/// later one has its index).
pub const UNSET: f32 = f32::MIN;

impl Node {
    /// What was typed into input `i` (None: nothing, so it's its default).
    pub fn typed(&self, i: usize) -> Option<[f32; 4]> {
        self.values.get(i).copied().filter(|v| v[0] != UNSET)
    }

    /// Types `v` into input `i`, leaving the inputs before it as they were.
    pub fn set_typed(&mut self, i: usize, v: [f32; 4]) {
        while self.values.len() <= i {
            self.values.push([UNSET; 4]);
        }
        self.values[i] = v;
    }
}

pub fn op(name: &str) -> Option<&'static Op> {
    OPS.iter().find(|o| o.name == name)
}

/// The functions the boxes use.
const HELPERS: &str = r#"
fn gx_hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn gx_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = gx_hash(i);
    let b = gx_hash(i + vec2<f32>(1.0, 0.0));
    let c = gx_hash(i + vec2<f32>(0.0, 1.0));
    let d = gx_hash(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn gx_rotate(p: vec2<f32>, c: vec2<f32>, turns: f32) -> vec2<f32> {
    let a = turns * 6.2831853;
    let d = p - c;
    return c + vec2<f32>(d.x * cos(a) - d.y * sin(a), d.x * sin(a) + d.y * cos(a));
}

fn gx_polar(p: vec2<f32>, c: vec2<f32>) -> vec2<f32> {
    let d = p - c;
    return vec2<f32>(length(d), atan2(d.y, d.x) / 6.2831853 + 0.5);
}

fn gx_hash3(p: vec3<f32>) -> f32 {
    return fract(sin(dot(p, vec3<f32>(127.1, 311.7, 74.7))) * 43758.5453);
}

fn gx_noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(gx_hash3(i), gx_hash3(i + vec3<f32>(1.0, 0.0, 0.0)), u.x), mix(gx_hash3(i + vec3<f32>(0.0, 1.0, 0.0)), gx_hash3(i + vec3<f32>(1.0, 1.0, 0.0)), u.x), u.y);
    let b = mix(mix(gx_hash3(i + vec3<f32>(0.0, 0.0, 1.0)), gx_hash3(i + vec3<f32>(1.0, 0.0, 1.0)), u.x), mix(gx_hash3(i + vec3<f32>(0.0, 1.0, 1.0)), gx_hash3(i + vec3<f32>(1.0, 1.0, 1.0)), u.x), u.y);
    return mix(a, b, u.z);
}

fn gx_triplanar(p: vec3<f32>, n: vec3<f32>, scale: f32, sharp: f32) -> vec4<f32> {
    var w = pow(abs(n), vec3<f32>(max(sharp, 1.0)));
    w = w / max(w.x + w.y + w.z, 0.0001);
    let q = p * scale;
    return gx_tex(fract(q.zy)) * w.x + gx_tex(fract(q.xz)) * w.y + gx_tex(fract(q.xy)) * w.z;
}

// A height's slope across the screen, turned into a surface direction (bump mapping).
fn gx_bump(n: vec3<f32>, p: vec3<f32>, h: f32, k: f32) -> vec3<f32> {
    let dpx = dpdx(p);
    let dpy = dpdy(p);
    let r1 = cross(dpy, n);
    let r2 = cross(n, dpx);
    let det = dot(dpx, r1);
    let grad = sign(det) * (dpdx(h) * r1 + dpdy(h) * r2);
    let b = abs(det) * n - k * grad;
    return select(n, normalize(b), dot(b, b) > 0.0);
}

fn gx_hue(c: vec4<f32>, turns: f32) -> vec4<f32> {
    // Turned around the gray axis.
    let k = vec3<f32>(0.57735);
    let a = turns * 6.2831853;
    let ca = cos(a);
    let rgb = c.rgb * ca + cross(k, c.rgb) * sin(a) + k * dot(k, c.rgb) * (1.0 - ca);
    return vec4<f32>(rgb, c.a);
}
"#;

fn num(v: f32) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    // Written as f32 ("1.5f"), so WGSL never treats them as numbers to work out ahead.
    let s = format!("{:?}", v);
    if s.contains('.') || s.contains('e') {
        format!("{}f", s)
    } else {
        format!("{}.0f", s)
    }
}

fn literal(v: [f32; 4], t: T) -> String {
    match t {
        T::F => num(v[0]),
        _ => format!("{}({})", t.wgsl(), v[..t.dims()].iter().map(|x| num(*x)).collect::<Vec<_>>().join(", ")),
    }
}

/// An expression of one type as another (a number spread out; a vector cut or filled in).
pub fn convert(e: &str, from: T, to: T) -> String {
    use T::*;
    match (from, to) {
        (a, b) if a == b => e.to_string(),
        (F, _) => format!("{}({})", to.wgsl(), e),
        (_, F) => format!("({}).x", e),
        (V2, V3) => format!("vec3<f32>({}, 0.0)", e),
        (V2, V4) => format!("vec4<f32>({}, 0.0, 1.0)", e),
        (V3, V4) => format!("vec4<f32>({}, 1.0)", e),
        (V4, V3) => format!("({}).xyz", e),
        (_, V2) => format!("({}).xy", e),
        _ => e.to_string(),
    }
}

/// The type of a shader value a default names.
fn expr_type(e: &str) -> T {
    match e {
        "uv" => T::V2,
        "time" => T::F,
        "world3" | "normal3" => T::V3,
        _ => T::V4,
    }
}

impl Graph {
    /// A new graph: what comes in goes straight out.
    pub fn new(kind: Kind) -> Graph {
        Graph {
            kind,
            nodes: vec![
                Node { id: 1, op: "Color in".into(), x: 40.0, y: 80.0, values: Vec::new() },
                Node { id: 2, op: OUTPUT.into(), x: 420.0, y: 80.0, values: Vec::new() },
            ],
            links: vec![Link { from: 1, out: 0, to: 2, input: 0 }],
        }
    }

    pub fn parse(text: &str) -> Result<Graph, String> {
        ron::from_str(text).map_err(|e| e.to_string())
    }

    pub fn to_text(&self) -> String {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default()).unwrap_or_default()
    }

    pub fn node(&self, id: u32) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// Does it change over time (so a preview keeps drawing)?
    pub fn moves(&self) -> bool {
        self.nodes.iter().any(|n| matches!(n.op.as_str(), "Time" | "Scroll" | "Wave"))
    }

    pub fn next_id(&self) -> u32 {
        self.nodes.iter().map(|n| n.id).max().unwrap_or(0) + 1
    }

    /// The wire into an input, if one is.
    pub fn link_into(&self, to: u32, input: usize) -> Option<Link> {
        self.links.iter().copied().find(|l| l.to == to && l.input == input)
    }

    /// The type of a box's output (for showing, and for joining).
    pub fn out_type(&self, id: u32, out: usize) -> T {
        self.types(id, &mut Vec::new()).get(out).copied().unwrap_or(T::F)
    }

    fn types(&self, id: u32, seen: &mut Vec<u32>) -> Vec<T> {
        let Some(n) = self.node(id) else { return Vec::new() };
        let Some(o) = op(&n.op) else { return Vec::new() };
        if seen.contains(&id) {
            return vec![T::F; o.outputs.len()];
        }
        seen.push(id);
        let own = self.own_type(n, o, seen);
        seen.pop();
        o.outputs
            .iter()
            .map(|(_, t, _)| t.unwrap_or(own))
            .collect()
    }

    /// A box's own type: the widest of what's wired into its "any" inputs.
    fn own_type(&self, n: &Node, o: &Op, seen: &mut Vec<u32>) -> T {
        // (Dot and Normalize only work on vectors.)
        let mut t = if matches!(o.name, "Dot" | "Normalize") { T::V2 } else { T::F };
        for (i, (_, kind, _)) in o.inputs.iter().enumerate() {
            if *kind != In::Any {
                continue;
            }
            if let Some(l) = self.link_into(n.id, i) {
                let from = self.types(l.from, seen).get(l.out).copied().unwrap_or(T::F);
                t = t.max(from);
            } else if let Some(v) = n.typed(i) {
                // A typed-in value with more than one part different makes it a color.
                if v[1] != v[0] || v[2] != v[0] || v[3] != v[0] {
                    t = t.max(T::V4);
                }
            }
        }
        t
    }

    /// The graph as WGSL: the function its kind needs, ready to go where a .wgsl would.
    pub fn to_wgsl(&self) -> Result<String, String> {
        let out = self.nodes.iter().find(|n| n.op == OUTPUT).ok_or("the graph has no Output box")?;
        let mut lines = Vec::new();
        let mut done: Vec<(u32, Vec<(String, T)>)> = Vec::new();
        let color = self.input_expr(out, 0, T::V4, &mut lines, &mut done, &mut Vec::new())?;
        // A 3D material's light of its own and surface direction (only wired ones are worked out).
        let extra = if self.kind == Kind::Material {
            let emission = self.input_expr(out, 1, T::V3, &mut lines, &mut done, &mut Vec::new())?;
            let normal = self.input_expr(out, 2, T::V3, &mut lines, &mut done, &mut Vec::new())?;
            Some((emission, normal))
        } else {
            None
        };
        let body = lines.iter().map(|l| format!("    {}\n", l)).collect::<String>();
        let (head, setup, tex) = match self.kind {
            Kind::Sprite => (
                "fn sprite(base: vec4<f32>, uv: vec2<f32>, world: vec2<f32>, time: f32, values: vec4<f32>) -> vec4<f32>",
                "    let world3 = vec3<f32>(world, 0.0);\n    let normal3 = vec3<f32>(0.0, 0.0, 1.0);\n",
                "sprite_texture(p)",
            ),
            Kind::Post => (
                "fn post(color: vec4<f32>, uv: vec2<f32>, time: f32, values: vec4<f32>) -> vec4<f32>",
                "    let base = color;\n    let world3 = vec3<f32>(uv, 0.0);\n    let normal3 = vec3<f32>(0.0, 0.0, 1.0);\n",
                "post_texture(p)",
            ),
            Kind::Material => (
                "fn material(base: vec4<f32>, uv: vec2<f32>, world: vec3<f32>, normal: vec3<f32>, time: f32) -> vec4<f32>",
                "    let values = vec4<f32>(0.0);\n    let world3 = world;\n    let normal3 = normal;\n",
                "textureSampleLevel(tex, samp, p, 0.0)",
            ),
        };
        let top = format!("// Made from a node shader (.jshader) by GEX.\n{}\nfn gx_tex(p: vec2<f32>) -> vec4<f32> {{\n    return {};\n}}\n\n", HELPERS, tex);
        Ok(match extra {
            // material_full: the color, the light it gives off and its normal, worked out once
            // (the renderer lights it with these); material is there for the usual contract.
            Some((emission, normal)) => format!(
                "{}struct MaterialOut {{\n    color: vec4<f32>,\n    emission: vec3<f32>,\n    normal: vec3<f32>,\n}}\n\nfn material_full(base: vec4<f32>, uv: vec2<f32>, world: vec3<f32>, normal: vec3<f32>, time: f32) -> MaterialOut {{\n{}{}    return MaterialOut({}, {}, normalize({}));\n}}\n\n{} {{\n    return material_full(base, uv, world, normal, time).color;\n}}\n",
                top, setup, body, color, emission, normal, head
            ),
            None => format!("{}{} {{\n{}{}    return {};\n}}\n", top, head, setup, body, color),
        })
    }

    /// What goes into a box's input, as `want`.
    fn input_expr(&self, n: &Node, i: usize, want: T, lines: &mut Vec<String>, done: &mut Vec<(u32, Vec<(String, T)>)>, path: &mut Vec<u32>) -> Result<String, String> {
        let o = op(&n.op).ok_or_else(|| format!("unknown box {}", n.op))?;
        if let Some(l) = self.link_into(n.id, i) {
            let outs = self.emit(l.from, lines, done, path)?;
            let (e, t) = outs.get(l.out).cloned().ok_or("a wire to an output that isn't there")?;
            return Ok(convert(&e, t, want));
        }
        let def = n.typed(i).map(Def::N).unwrap_or_else(|| o.inputs.get(i).map(|x| x.2).unwrap_or(Z));
        Ok(match def {
            Def::N(v) => literal(v, want),
            Def::Expr(e) => convert(e, expr_type(e), want),
        })
    }

    /// Writes a box (and what feeds it) once: its outputs' names and types.
    fn emit(&self, id: u32, lines: &mut Vec<String>, done: &mut Vec<(u32, Vec<(String, T)>)>, path: &mut Vec<u32>) -> Result<Vec<(String, T)>, String> {
        if let Some((_, v)) = done.iter().find(|d| d.0 == id) {
            return Ok(v.clone());
        }
        if path.contains(&id) {
            return Err("the wires go round in a loop".into());
        }
        let n = self.node(id).ok_or("a wire from a box that isn't there")?;
        let o = op(&n.op).ok_or_else(|| format!("unknown box {}", n.op))?;
        path.push(id);
        let own = self.own_type(n, o, &mut Vec::new());
        let mut args = Vec::new();
        for (i, (_, kind, _)) in o.inputs.iter().enumerate() {
            let want = match kind {
                In::Is(t) => *t,
                In::Any => own,
            };
            args.push(self.input_expr(n, i, want, lines, done, path)?);
        }
        path.pop();
        let mut outs = Vec::new();
        for (k, (_, t, code)) in o.outputs.iter().enumerate() {
            let t = t.unwrap_or(own);
            let mut e = code.replace("$T", t.wgsl());
            if o.constant > 0 {
                let v = n.values.first().copied().unwrap_or([0.0, 0.0, 0.0, 1.0]);
                e = e.replace("$v", &literal(v, t));
            }
            for (i, a) in args.iter().enumerate().rev() {
                e = e.replace(&format!("${}", i), a);
            }
            let name = format!("n{}_{}", id, k);
            lines.push(format!("let {}: {} = {};", name, t.wgsl(), e));
            outs.push((name, t));
        }
        done.push((id, outs.clone()));
        Ok(outs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphs_become_wgsl() {
        let mut g = Graph::new(Kind::Sprite);
        let w = g.to_wgsl().unwrap();
        assert!(w.contains("fn sprite(") && w.contains("return n1_0;"), "{}", w);
        // Color in × a color, mixed toward its gray by a noise.
        g.nodes.push(Node { id: 3, op: "Color".into(), values: vec![[1.0, 0.5, 0.2, 1.0]], ..Default::default() });
        g.nodes.push(Node { id: 4, op: "Multiply".into(), ..Default::default() });
        g.nodes.push(Node { id: 5, op: "Noise".into(), ..Default::default() });
        g.nodes.push(Node { id: 6, op: "Mix".into(), ..Default::default() });
        g.links = vec![
            Link { from: 1, out: 0, to: 4, input: 0 },
            Link { from: 3, out: 0, to: 4, input: 1 },
            Link { from: 4, out: 0, to: 6, input: 0 },
            Link { from: 1, out: 1, to: 6, input: 1 },
            Link { from: 5, out: 0, to: 6, input: 2 },
            Link { from: 6, out: 0, to: 2, input: 0 },
        ];
        assert_eq!(g.out_type(4, 0), T::V4);
        let w = g.to_wgsl().unwrap();
        assert!(w.contains("let n4_0: vec4<f32> = (n1_0 * n3_0);"), "{}", w);
        assert!(w.contains("mix(n4_0, vec4<f32>(n1_1), n5_0)"), "{}", w);
        assert!(Graph::new(Kind::Post).to_wgsl().unwrap().contains("fn post("));
        // A value typed into a later input leaves an earlier one (uv here) as it was.
        let mut t = Node { id: 7, op: "Tiling and offset".into(), ..Default::default() };
        t.set_typed(1, [2.0; 4]);
        assert!(t.typed(0).is_none() && t.typed(1) == Some([2.0; 4]));
        // Round trip, and a loop is caught.
        assert_eq!(Graph::parse(&g.to_text()).unwrap(), g);
        g.links.push(Link { from: 6, out: 0, to: 4, input: 1 });
        g.links.retain(|l| !(l.to == 4 && l.input == 1 && l.from == 3));
        assert!(g.to_wgsl().is_err());
    }
}
