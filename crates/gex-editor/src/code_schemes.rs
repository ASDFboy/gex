//! Code colour schemes (Monokai, Dracula, One Dark, Solarized...): how scripts are coloured,
//! chosen on their own, apart from GEX's theme. "" means the GEX theme's own code colours.

use crate::themes::{Col, CodeLook, Ink};
use std::cell::RefCell;
use std::rc::Rc;

pub struct Scheme {
    pub name: &'static str,
    pub light: bool,
    /// Background, text, comments, keywords, built-ins, engine commands, events and $vars,
    /// text in quotes, numbers, function names, TRUE/FALSE/NULL, punctuation.
    c: [u32; 12],
    /// Selection, the cursor's line, line numbers, cursor.
    e: [u32; 4],
    italic_comments: bool,
}

const fn s(name: &'static str, light: bool, c: [u32; 12], e: [u32; 4], italic_comments: bool) -> Scheme {
    Scheme { name, light, c, e, italic_comments }
}

//                 bg        text      comment   keyword   builtin   engine    event     string    number    function  constant  punct       selection current   line no.  cursor
pub const SCHEMES: &[Scheme] = &[
    s("Monokai", false, [0x272822, 0xf8f8f2, 0x75715e, 0xf92672, 0x66d9ef, 0xa6e22e, 0xfd971f, 0xe6db74, 0xae81ff, 0xa6e22e, 0xae81ff, 0xf8f8f2], [0x49483e, 0x3e3d32, 0x90908a, 0xf8f8f0], false),
    s("Dracula", false, [0x282a36, 0xf8f8f2, 0x6272a4, 0xff79c6, 0x8be9fd, 0x50fa7b, 0xffb86c, 0xf1fa8c, 0xbd93f9, 0x50fa7b, 0xbd93f9, 0xf8f8f2], [0x44475a, 0x323443, 0x6272a4, 0xf8f8f2], false),
    s("One Dark", false, [0x282c34, 0xabb2bf, 0x5c6370, 0xc678dd, 0x56b6c2, 0xe5c07b, 0xd19a66, 0x98c379, 0xd19a66, 0x61afef, 0xd19a66, 0xabb2bf], [0x3e4451, 0x2c313c, 0x636d83, 0x528bff], true),
    s("One Light", true, [0xfafafa, 0x383a42, 0xa0a1a7, 0xa626a4, 0x0184bc, 0xc18401, 0x986801, 0x50a14f, 0x986801, 0x4078f2, 0x986801, 0x383a42], [0xe5e5e6, 0xf0f0f1, 0x9d9d9f, 0x526fff], true),
    s("VS Code Dark+", false, [0x1e1e1e, 0xd4d4d4, 0x6a9955, 0x569cd6, 0xdcdcaa, 0x4ec9b0, 0x9cdcfe, 0xce9178, 0xb5cea8, 0xdcdcaa, 0x569cd6, 0xd4d4d4], [0x264f78, 0x282828, 0x858585, 0xaeafad], false),
    s("VS Code Light+", true, [0xffffff, 0x000000, 0x008000, 0x0000ff, 0x795e26, 0x267f99, 0x001080, 0xa31515, 0x098658, 0x795e26, 0x0000ff, 0x000000], [0xadd6ff, 0xf3f3f3, 0x237893, 0x000000], false),
    s("GitHub Dark", false, [0x0d1117, 0xc9d1d9, 0x8b949e, 0xff7b72, 0x79c0ff, 0xffa657, 0xffa657, 0xa5d6ff, 0x79c0ff, 0xd2a8ff, 0x79c0ff, 0xc9d1d9], [0x264f78, 0x161b22, 0x6e7681, 0xc9d1d9], false),
    s("GitHub Light", true, [0xffffff, 0x24292f, 0x6e7781, 0xcf222e, 0x0550ae, 0x953800, 0x953800, 0x0a3069, 0x0550ae, 0x8250df, 0x0550ae, 0x24292f], [0xb6e3ff, 0xf6f8fa, 0x8c959f, 0x24292f], false),
    s("Solarized Dark", false, [0x002b36, 0x839496, 0x586e75, 0x859900, 0x268bd2, 0xb58900, 0xcb4b16, 0x2aa198, 0xd33682, 0x268bd2, 0x6c71c4, 0x839496], [0x073642, 0x073642, 0x586e75, 0x93a1a1], true),
    s("Solarized Light", true, [0xfdf6e3, 0x657b83, 0x93a1a1, 0x859900, 0x268bd2, 0xb58900, 0xcb4b16, 0x2aa198, 0xd33682, 0x268bd2, 0x6c71c4, 0x657b83], [0xeee8d5, 0xeee8d5, 0x93a1a1, 0x586e75], true),
    s("Nord", false, [0x2e3440, 0xd8dee9, 0x616e88, 0x81a1c1, 0x88c0d0, 0x8fbcbb, 0xd08770, 0xa3be8c, 0xb48ead, 0x88c0d0, 0x81a1c1, 0xeceff4], [0x434c5e, 0x3b4252, 0x4c566a, 0xd8dee9], false),
    s("Gruvbox Dark", false, [0x282828, 0xebdbb2, 0x928374, 0xfb4934, 0x8ec07c, 0xfabd2f, 0xfe8019, 0xb8bb26, 0xd3869b, 0x83a598, 0xd3869b, 0xebdbb2], [0x504945, 0x3c3836, 0x7c6f64, 0xebdbb2], true),
    s("Gruvbox Light", true, [0xfbf1c7, 0x3c3836, 0x928374, 0x9d0006, 0x427b58, 0xb57614, 0xaf3a03, 0x79740e, 0x8f3f71, 0x076678, 0x8f3f71, 0x3c3836], [0xd5c4a1, 0xebdbb2, 0xa89984, 0x3c3836], true),
    s("Tokyo Night", false, [0x1a1b26, 0xc0caf5, 0x565f89, 0xbb9af7, 0x7dcfff, 0x0db9d7, 0xff9e64, 0x9ece6a, 0xff9e64, 0x7aa2f7, 0xff9e64, 0x89ddff], [0x283457, 0x1f2335, 0x3b4261, 0xc0caf5], true),
    s("Catppuccin Mocha", false, [0x1e1e2e, 0xcdd6f4, 0x6c7086, 0xcba6f7, 0x89dceb, 0xf9e2af, 0xfab387, 0xa6e3a1, 0xfab387, 0x89b4fa, 0xfab387, 0x9399b2], [0x45475a, 0x313244, 0x7f849c, 0xf5e0dc], true),
    s("Catppuccin Latte", true, [0xeff1f5, 0x4c4f69, 0x9ca0b0, 0x8839ef, 0x04a5e5, 0xdf8e1d, 0xfe640b, 0x40a02b, 0xfe640b, 0x1e66f5, 0xfe640b, 0x7c7f93], [0xacb0be, 0xe6e9ef, 0x8c8fa1, 0xdc8a78], true),
    s("Night Owl", false, [0x011627, 0xd6deeb, 0x637777, 0xc792ea, 0x82aaff, 0xffcb8b, 0xaddb67, 0xecc48d, 0xf78c6c, 0x82aaff, 0xff5874, 0x7fdbca], [0x1d3b53, 0x0b2942, 0x4b6479, 0x80a4c2], true),
    s("Material Palenight", false, [0x292d3e, 0xa6accd, 0x676e95, 0xc792ea, 0x89ddff, 0xffcb6b, 0xf78c6c, 0xc3e88d, 0xf78c6c, 0x82aaff, 0xff5370, 0x89ddff], [0x3c435e, 0x2f3346, 0x4e5579, 0xffcc00], true),
    s("Ayu Dark", false, [0x0b0e14, 0xbfbdb6, 0x565b66, 0xff8f40, 0x59c2ff, 0x39bae6, 0xf29668, 0xaad94c, 0xd2a6ff, 0xffb454, 0xd2a6ff, 0xbfbdb6], [0x1b3a5b, 0x131721, 0x6c7380, 0xe6b450], true),
    s("Ayu Light", true, [0xfcfcfc, 0x5c6166, 0xadaeb1, 0xfa8d3e, 0x399ee6, 0x55b4d4, 0xed9366, 0x86b300, 0xa37acc, 0xf2ae49, 0xa37acc, 0x5c6166], [0xd3e1f5, 0xf3f4f5, 0x8a9199, 0xffaa33], true),
    s("Tomorrow Night", false, [0x1d1f21, 0xc5c8c6, 0x969896, 0xb294bb, 0x8abeb7, 0xf0c674, 0xde935f, 0xb5bd68, 0xde935f, 0x81a2be, 0xde935f, 0xc5c8c6], [0x373b41, 0x282a2e, 0x707880, 0xaeafad], false),
    s("Cobalt2", false, [0x193549, 0xffffff, 0x0088ff, 0xff9d00, 0xffc600, 0x80ffbb, 0xff628c, 0x3ad900, 0xff628c, 0xffc600, 0xff628c, 0xe1efff], [0x0050a4, 0x1f4662, 0xaaaaaa, 0xffc600], true),
    s("Everforest", false, [0x2d353b, 0xd3c6aa, 0x859289, 0xe67e80, 0x83c092, 0xdbbc7f, 0xe69875, 0xa7c080, 0xd699b6, 0xa7c080, 0xd699b6, 0xd3c6aa], [0x475258, 0x343f44, 0x7a8478, 0xd3c6aa], true),
    s("Rosé Pine", false, [0x191724, 0xe0def4, 0x6e6a86, 0xc4a7e7, 0x9ccfd8, 0xebbcba, 0xf6c177, 0xf6c177, 0xebbcba, 0x9ccfd8, 0xeb6f92, 0x908caa], [0x403d52, 0x1f1d2e, 0x6e6a86, 0xe0def4], true),
    s("Kanagawa", false, [0x1f1f28, 0xdcd7ba, 0x727169, 0x957fb8, 0x7fb4ca, 0x7aa89f, 0xffa066, 0x98bb6c, 0xd27e99, 0x7e9cd8, 0xffa066, 0x9cabca], [0x2d4f67, 0x2a2a37, 0x54546d, 0xc8c093], true),
    s("Xcode Light", true, [0xffffff, 0x000000, 0x5d6c79, 0x9b2393, 0x3900a0, 0x0b4f79, 0x643820, 0xc41a16, 0x1c00cf, 0x326d74, 0x9b2393, 0x000000], [0xb4d8fd, 0xecf5ff, 0xa6a6a6, 0x000000], false),
];

fn col(x: u32) -> Col {
    Col::rgb((x >> 16) as u8, (x >> 8) as u8, x as u8)
}

fn ink(x: u32) -> Ink {
    Ink { color: col(x), ..Default::default() }
}

impl Scheme {
    /// `base` (the GEX theme's code look) in this scheme's colours; the font, sizes and the rest stay.
    pub fn apply(&self, base: &CodeLook) -> CodeLook {
        let c = self.c;
        let [sel, cur, ln, cursor] = self.e;
        let alpha = |x: u32, a: u8| {
            let k = col(x);
            let [r, g, b, _] = k.c().to_array();
            Col::rgba(r, g, b, a)
        };
        CodeLook {
            background: col(c[0]),
            plain: ink(c[1]),
            comment: Ink { italic: self.italic_comments, ..ink(c[2]) },
            keyword: ink(c[3]),
            builtin: ink(c[4]),
            engine: ink(c[5]),
            event: ink(c[6]),
            string: ink(c[7]),
            number: ink(c[8]),
            function: Some(ink(c[9])),
            constant: Some(ink(c[10])),
            punctuation: ink(c[11]),
            selection: alpha(sel, 200),
            current_line: col(cur),
            line_numbers: col(ln),
            gutter: col(c[0]),
            cursor: col(cursor),
            indent_guide: if self.light { Col::rgba(0, 0, 0, 22) } else { Col::rgba(255, 255, 255, 18) },
            ..base.clone()
        }
    }
}

pub fn find(name: &str) -> Option<&'static Scheme> {
    SCHEMES.iter().find(|s| s.name == name)
}

fn file() -> std::path::PathBuf {
    crate::state::config_dir().join("code_colors.txt")
}

thread_local! {
    /// The chosen scheme ("" for the theme's own), read from the config dir the first time.
    static CHOSEN: RefCell<Option<String>> = const { RefCell::new(None) };
    /// The code look last worked out: (theme, scheme, look).
    static CACHE: RefCell<Option<(Rc<crate::themes::Theme>, String, Rc<CodeLook>)>> = const { RefCell::new(None) };
}

/// The scheme in use ("" for the GEX theme's own colours).
pub fn chosen() -> String {
    CHOSEN.with(|c| c.borrow_mut().get_or_insert_with(|| gex_core::disk::read_to_string(file()).map(|s| s.trim().to_string()).unwrap_or_default()).clone())
}

pub fn choose(name: &str) {
    CHOSEN.with(|c| *c.borrow_mut() = Some(name.to_string()));
    let f = file();
    if let Some(d) = f.parent() {
        let _ = gex_core::disk::create_dir_all(d);
    }
    let _ = gex_core::disk::write(f, name);
}

/// How code looks now: the GEX theme's code look, in the chosen scheme's colours.
pub fn look() -> Rc<CodeLook> {
    let theme = crate::themes::current();
    let name = chosen();
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if let Some((k, n, l)) = c.as_ref() {
            if Rc::ptr_eq(k, &theme) && *n == name {
                return l.clone();
            }
        }
        let l = Rc::new(match find(&name) {
            Some(s) => s.apply(&theme.code),
            None => theme.code.clone(),
        });
        *c = Some((theme, name, l.clone()));
        l
    })
}
