# Objects

Every blueprint is a tree of objects. Add one with the **+** button in the Hierarchy (or `:add Kind`),
and change its properties in the Inspector. Any property can be read and changed from a script
(`self.width = 64`, `SET("Door", "color", "#ff0000")`); a property you invent (`self.hp = 3`)
just becomes a new property on that object.

Positions: 2D objects use pixels with y going down; 3D objects use metres with y going up.
Rotations are in degrees. A child moves, turns and scales with its parent.

Origin: every object has one, a point of its own picture or box in pixels from its top-left
corner. That point sits at the object's position; the object turns and scales around it, the
editor's move, turn and scale handles sit on it, and its children are placed from it (a child
at 0, 0 sits right on it). New sprites and 2D shapes start with it in their middle (16, 16 for
32 × 32), and it keeps its place on them when their size changes. A 10 × 10 sprite with origin
5, 5 placed at 0, 0 under a parent sits centered on the parent's origin.

## General

| Kind | What it is | Main properties |
|---|---|---|
| `Object` | an empty object: a folder, or a holder for scripts (game managers) | |
| `Animator` | plays clips made in the Timeline: property values (position, color, any number, text or switch) keyed over time, on its parent and the objects under it | `clips` (the .anim file the Timeline saves), `autoplay` (a clip to start with), `speed`. An **events** track (+ Track → events) runs `on_<name>()` on its object when the clip passes each of its keys (a footstep sound, a hitbox). Scripts use `PLAY_CLIP`, `STOP_CLIP`, `CLIP_PLAYING` and get `on_clip_end(clip)` (or `on_clip_end(clip, animator)`, with the Animator's name). Put it under the thing it animates. |
| `Timer` | counts down, then runs `on_timeout(name)` on itself and its parent and `on_timeout_<name>()` on every script | `wait_time` (seconds), `running` (counting from the start when on; off pauses it), `repeat` (starts over each time; off stops after once); live: `time_left`. `PLAY(timer)` starts it over, `STOP(timer)` stops it. Simpler than `TIMER()` in a script when you want to see and tweak it in the editor. |
| `Sound` | a sound you can start and stop | `stream` (a sound file: see [File formats](#file-formats)), `volume`, `pitch`, `loop`, `autoplay`; `spatial` makes it quieter the farther it is from the camera (silent at `range`: 0 = 25 m in 3D, 1000 px in 2D) and moves it left or right to where it is; `pan` (-1 left to 1 right) when not spatial; `echo` (0 to 1) and `echo_delay` (seconds) for caves and halls. Put it under the thing making the noise. |

## 2D

**What draws on top:** z (the third Position number). Higher z draws over lower z, and an
object's z adds to its parents' (a group at z 5 with a child at z -1 puts the child at 4); a
parent's scale never changes it. Things at the same z draw in Hierarchy order, lower in the list
on top. `layer` adds to z, for drawing order that scripts change without moving anything; it's
0 for every kind (TileMap2D used to start at -5 and Label2D at 10). Clicks (`on_clicked`,
`OBJECTS_AT`) find the top one the same way.

| Kind | What it is | Main properties |
|---|---|---|
| `Object2D` | an empty 2D object to group others; `y_sort` on: what's directly in it draws lower-on-the-screen on top (top-down and isometric games; z still counts first) | `y_sort` |
| `Sprite2D` | a picture or a colored rectangle | `texture`, `width`, `height`, `color` (tint), `layer` (higher draws on top), `flip_h`, `flip_v`, `parallax_x/y`, `repeat_x/y`, `slice` (nine-slice: that many of the picture's pixels on each side keep their size when it's stretched, for panels and frames), `video` (an .mp4 shown as its picture, with its sound) with `video_playing`, `video_loop`, `video_volume`, `solid` (a wall its own size, turning with it) and `solid_shape` (box or circle), `mouse_precise`; effects `brightness`, `hue`, `saturation`, `invert`, and a custom `shader` with `value_1`–`value_4` (see SHADERS.md) |
| `Label2D` | text in the world (moves with the camera), in layer order with sprites | `text`, `size`, `color`, `font`, `layer`, `align` (left, center, right), `valign` (top, middle, bottom), `wrap_width`, `outline` and `outline_color`; turns and scales with its transform |
| `Camera2D` | what the game shows; follows its parent | `zoom`, `current`, `smoothing` (0 = locked on, higher = catches up faster), `limits` with `limit_left/top/right/bottom` (the view stays inside), `ambient` (below white darkens the blueprint for Light2Ds) |
| `Light2D` | a light in a dark 2D blueprint | `color`, `energy`, `radius`, `texture` (a soft glow if empty) |
| `Canvas2D` | a picture scripts draw into, kept from frame to frame (Scratch's pen layer) | `width`, `height` (its pixels), `solid` and `solid_shape` (a wall its own size, as for sprites), `clear_color` (what it starts as; see-through by default), `color`, `opacity`, `layer`. Draw into it with any `DRAW_*` and `target: "<its name>"`; `CLEAR_CANVAS` empties it |
| `Collider2D` | an area that reports overlaps (pickups, triggers) with other colliders and bodies | `shape` (box / circle / capsule / polygon), `width`, `height`, `radius`, `points`, `layer`, `mask` |
| `Body2D` | a physics object | `body` (dynamic / kinematic / static), `shape` (box / circle), `width`, `height`, `radius`, `friction`, `bounce`, `density`, `gravity_scale`, `fixed_rotation`, `one_way` (a platform solid only from above), `joint` (hinge / spring / rope / weld to a point in the world or to `joint_to`'s body, at `joint_x`, `joint_y` from its middle; `joint_length`, `joint_stiffness`, `joint_damping`); live: `vx`, `vy`, `on_floor` |
| `TileMap2D` | a grid of tiles from one tileset picture | `tileset`, `tile_width`, `tile_height`, `autotile`, `solid`, `solid_tiles`, `ramps_up`, `ramps_down` |
| `Particles2D` | sparks, smoke, dust, trails | `emitting`, `rate` (per second), `lifetime`, `direction` (degrees, -90 = up), `spread`, `speed`, `speed_random`, `gravity`, `size` → `size_end`, `color` → `color_end`, `spin`, `area` (radius they start in) or `area_width`/`area_height` (a rectangle), `texture` (a soft dot if empty); also `three_colors` with `color_mid`, `size_random`, `aspect`, `lifetime_random`, `acceleration`, `damping`, `gravity_direction`, `direction_wiggle`, `start_rotation` and `start_rotation_random`, `align` (face the way they fly), and animated textures: `hframes`, `vframes`, `frame_count`, `anim_fps` (0: once over their life), `frame_random` |

**Sprite animation.** A sprite sheet is one picture cut into `hframes` × `vframes` cells; `frame`
picks one. Name animations in `animations`, like `idle=0; walk=1-5; jump=6,7,8`, then
`ANIMATE(NULL, "walk")` (speed from `anim_fps`, looping from `anim_loop`).
The easy way: select the sprite and press **Sprite sheet & animations…** in Properties. Set the
columns and rows (or **Square frames**), press **+ Animation**, click frames in order (right-click
takes one out), and watch the preview; the round button marks the one that plays when the game starts.

**Sprites made from a picture.** Select a picture in Assets and press **Make a sprite…**: its
frames (across, down, how many), origin (click the picture), frames a second and how the mouse
finds it (box, ellipse or its visible pixels) are kept beside it (`<picture>.sprite`), like a
GameMaker sprite. Every Sprite2D showing that picture uses them (instead of its own hframes,
vframes and pivot), plays through its frames by itself (its `picture_speed` multiplies the
speed; 0 stops it) and is sized to one frame when the picture is put on it. DRAW_SPRITE uses
them too.

**Drawing sprites (the Sprite editor).** **+ Asset → Sprite** (a new .png), or right-click a
picture → **Edit in Sprite editor**. It's laid out like Aseprite: menus along the top, the
tool's options under them, the palette on the left, the tools on the right, the timeline and
a status bar at the bottom. It has:
- Tools: marquee, elliptical marquee, lasso, polygonal lasso and magic wand (Shift adds, Alt
  takes away), pencil (pixel-perfect lines), spray, eraser, eyedropper (or Alt+click), zoom, hand,
  move (or Ctrl with any tool), paint bucket, gradient, line, curve (drag a line, then drag to
  bend it), rectangle, ellipse, contour, polygon (click the corners), blur, jumble and text. Tools
  that share a button: right click it. Brush size, round or square brushes and symmetry work
  with them.
- Inks, as in Aseprite: Simple, Alpha compositing, Copy alpha+color, Lock alpha (paints only
  over pixels already there) and Shading (moves colors along the palette).
- A palette. Load any palette from lospec.com by its name.
- Layers with opacity, and animation frames with onion skin and a Play preview.
- Tags: name a run of frames as an animation (Shift+click frame numbers, then **+ Tag**).

It edits the picture itself: PNG, JPEG, GIF, BMP, TGA, WebP, TIFF, ICO, QOI and PNM pictures
are opened and saved in their own format (an animated GIF opens with its frames). Layers are for
drawing and are merged when it's saved. Frames are saved as a sprite sheet in the picture, with
the picture's sprite settings (frames, speed, and the tags as animations, which a Sprite2D showing
it can play with `animation`/ANIMATE without animations of its own), so any Sprite2D can show it.
Aseprite files (.aseprite, .ase) are opened and saved as Aseprite files, keeping their layers
(with opacity and blend modes), frames and their times, tags and palette, so you can go back and
forth between GEX and Aseprite.
**Use on Sprite2D** gives the selected Sprite2D the sheet, with the tags as its `animations`.
**Sprite → Export animated GIF** saves a .gif for sharing.

Keys are Aseprite's, while the mouse is over it: B pencil, Shift+B spray, E eraser, I
eyedropper, M marquee, Shift+M elliptical marquee, Q lasso, W magic wand, V move, H hand (or
Space, or the middle button), Z zoom, G bucket, Shift+G gradient, L line, U rectangle and
Shift+U ellipse (again: filled), D contour, Shift+D polygon, Shift+L curve, Shift+Q polygonal
lasso, R blur (again: jumble), T text; X swaps colors, [ and ] pick the palette color
before or after, + and - change the brush size, 1 to 6 zoom, Tab hides the timeline, Left and
Right step through frames, Alt+N adds a frame, Shift+N a layer, Enter plays, F fills and S
strokes the selection, Ctrl+A, Ctrl+D, Ctrl+Shift+I select, and Ctrl+Z, Ctrl+C, Ctrl+V and
Delete work on it. Change any of them in GEX settings → Shortcuts.

**Persistent objects.** Tick **Persistent** in the Inspector (or set `persistent`) and the object
comes along when the game moves to another blueprint (CHANGE_BLUEPRINT), with everything inside
it, like GameMaker's persistent: its scripts keep their variables and its timers keep running;
`on_create` doesn't run again.

**Backgrounds.** `parallax_x` below 1 makes a sprite (or tilemap) follow the camera only part
of the way, so it looks far off: 0.5 for distant hills, 0 for a sky that never moves. `repeat_x`
tiles it sideways forever, which is how scrolling backgrounds are made.

**2D lighting.** Set the Camera2D's `ambient` to a dark color (night blue, say) and add Light2D
objects: each one lights a soft circle. UI and text aren't darkened.

**Particles.** They play in the editor too, so you can tune them by eye. Leave `emitting` on for
a steady stream (smoke, a trail behind the player), or turn it off and call `BURST(object, 40)`
for one-off effects (an explosion, a coin pickup). Particles stay where they were thrown out, so a
moving emitter leaves a trail.

**Tilemaps.** Select a TileMap2D and the Inspector shows its tileset as a palette: click a tile,
then paint in the blueprint view (Shift erases). The tools under it: Pen paints what the
pointer goes over, Box fills a dragged rectangle, Fill fills the joined cells holding the same
tile, and Pick (or Alt+click with any tool) takes the tile under the pointer as the brush. Tile ids count left to right, top to bottom,
from 0. Paint anywhere, left of and above the map's origin too (the `tiles` text then starts
with a line like `@-3,-2`: the first cell's column and row). Solid tiles collide with bodies;
`solid_tiles` like `"0-3, 7"` limits which ones. Tiles listed in `ramps_up` or `ramps_down` are
ramps, solid only below the slant (going up or down to the right), so bodies walk and slide on
them. Tiles in `one_way_tiles` are platforms: solid only to what lands on them from above, so
bodies (and `MOVE`) jump up through them. `FIND_PATH` walks around the solid tiles.

**Autotiling.** A TileMap2D's `autotile` (under Tiles in Properties) makes tiles pick themselves by what's around them, so
edges and corners come out right as you paint:

- `off`: every tile is the one you painted.
- `simple`: one type of tile, which looks at its 4 sides (16 tiles).
- `complex`: as many types as you like (walls, grass, sand...). Each looks at 4 sides or at 8 (the
  corners too: 47 tiles), and you say what it does where it touches each other type: an edge, no
  edge (it goes on as if they were one), or tiles of its own (grass running into sand).

To set it up, pick a type and open "Set up": every case is a little picture
of where the type goes on. Click a case, then its tile in the tileset; the next empty case is
picked for you. If the tileset is laid out like the pictures (4 across and 4 down, or the 12 by 4
layout Godot's 3x3 template uses for 8 sides), "Fill from a block" and a click on its top left tile
sets them all. Cases without a tile use the nearest one that has, so a few tiles are enough to
start. Tiles made for touching another type are used for the whole cell, so keep such a type at least
two cells wide. A tile belongs to one type; giving it to another moves it.

Then pick a type and paint. The tiles around what you paint or erase follow, and Fill goes by type.
A single tile picked from the tileset is put down exactly as it is, and stays until something next to it
changes. Changing the setup redoes the whole map, in one undo step. `solid_tiles`, the ramps and
`one_way_tiles` take types by name (`"wall, 40-42"`). In scripts, `SET_TERRAIN` changes a cell's
type (NULL digs it out) and `TERRAIN` says which it is. The game itself only sees ordinary tiles,
so autotiling costs nothing while it runs.

## UI

UI objects are drawn on top of the game at fixed screen positions (they ignore cameras). `anchor`
(`top_left`, `top`, `top_right`, `left`, `center`, `right`, `bottom_left`, `bottom`,
`bottom_right`) is the object's origin: which point of it sits at its position. With `top_left`
the position is its top-left corner; with `center` it's its middle, so a 200-wide panel at
x 640 spans 540 to 740.

**Sticking to the window's edges.** Tick **Anchored** on a UI object and it sticks to the
window edge its `anchor` names: a `top_left` health bar stays in the window's top-left corner and
a `bottom_right` minimap in its bottom-right corner when the window is wider or taller than the
game (scale mode `expand`, and phones). What's under it comes along. Off (the default), it stays
in the game's own window-sized box in the middle.

**Menus with keys and gamepads.** Turn on Project settings → Display → `ui_navigation` (or call
`FOCUS("Play")` from a script) and arrow keys, a pad's d-pad or left stick move a ring between
Buttons, Checkboxes and Sliders, to the nearest one that way; Enter, Space or A presses it, and a
Slider takes left and right itself. `focus_color` sets the ring's color.

| Kind | What it is | Main properties | Events |
|---|---|---|---|
| `Panel` | a box to put other UI on | `width`, `height`, `color`, `border_color`, `border`, `radius`, `texture`, `slice` | |
| `Label` | text | `text`, `size`, `color`, `align`, `width` (lines wrap to fit it; 0: as wide as its text), `font` | |
| `Button` | a clickable button | `text`, `width`, `height`, `size`, `color`, `text_color`, `disabled`, `font`, `texture`, `slice` | `on_pressed()`, `on_pressed_<name>()` |
| `TextInput` | a box to type in | `text`, `placeholder`, `width`, `height` | `on_text_changed(text)`, `on_text_submitted(text)` |
| `ProgressBar` | a bar (health, loading) | `value`, `max`, `color`, `back_color` | |
| `Image` | a picture | `texture`, `width`, `height`, `color`, `slice` | |
| `Checkbox` | a box that's ticked or not, with text beside it (settings: full screen, sound on) | `text`, `checked`, `width`, `height`, `size`, `color`, `check_color`, `text_color`, `disabled`, `font` | `on_toggled(checked)`, `on_toggled_<name>(checked)` |
| `Slider` | a bar with a handle to drag (volume, difficulty, field of view) | `value`, `min`, `max`, `step` (1 = whole numbers, 0 = smooth), `width`, `height`, `color`, `back_color`, `disabled` | `on_value_changed(value)`, `on_value_changed_<name>(value)` |
| `Row` | places the UI objects under it side by side | `spacing`, `padding`, `align` (top / center / bottom) | |
| `Column` | places the UI objects under it one under another | `spacing`, `padding`, `align` (left / center / right) | |
| `Grid` | places the UI objects under it in a grid | `columns`, `spacing`, `padding` | |
| `ScrollBox` | a box the UI objects under it stack in and scroll through (mouse wheel, or its bar) | `width`, `height`, `spacing`, `padding`, `align`, `color` (background, clear by default), `bar_color`, `scroll` (how far down, in pixels; set it to scroll from a script) | |

**Layout.** Rows, Columns, Grids and ScrollBoxes place the UI objects directly under them, in
the order they're listed in the hierarchy (drag to reorder); those objects' own positions are
ignored, and anything under them moves along. Rows, Columns and Grids are exactly as big as what's
in them, so their `anchor` places the whole group: a Column with anchor `center` at the middle of
the screen is a centered menu. They nest: a Column of Rows makes a settings screen, a ScrollBox
of Rows a list. Hidden objects take no room.

**Fonts.** Drop a `.ttf` or `.otf` into the project and onto a Label's, Button's, TextInput's or
Label2D's `font`. A Label2D (and DRAW_TEXT) can also name a font installed on the computer, like
`Times New Roman` or `Arial`: nothing is copied into the project. Where it isn't installed, a
look-alike is used if there is one (Liberation Serif for Times New Roman on Linux), else the
built-in font.

**Rich text.** Labels, buttons and Label2Ds understand tags: `[color=#ff8800]hot[/color]`,
`[color=red]`, `[size=32]big[/size]`, `[i]italic[/i]`, `[u]underline[/u]`, `[s]struck[/s]`,
`[bg=#000000]highlight[/bg]`.

**Picture panels (nine-slice).** Give a Panel, Button or Image a `texture` and a `slice` in
pixels: the corners and edges of the picture keep their size and only the middle stretches, so
one small frame image makes boxes of any size.

## 3D

| Kind | What it is | Main properties |
|---|---|---|
| `Object3D` | an empty 3D object to group others | |
| `Mesh3D` | a shape or a model | `mesh` (`cube`, `sphere`, `plane`, `quad`, `terrain`, or a model file: see [File formats](#file-formats)), `color`, `texture`, `uv_scale_x/y`, `cast_shadows`, `collision` (shown as Solid); material: `normal_map`, `specular` (0 matte to 1 glossy), `emissive` (glows; with bloom, it shines), `unlit`, `shader` (see [SHADERS.md](SHADERS.md)); more material (all optional, nothing changes until set): `roughness_map` (white rough, black glossy) and `roughness_strength`, `metallic` (0 to 1) and `metallic_map`, `reflect` (0 to 1: how much it mirrors the sky) and `reflect_blur`, `height_map` (white high) with `height_scale` and `height_invert` (parallax depth), `ao_map` (ambient occlusion: dark in creases) and `ao_strength`, `model_maps` (a glTF model's own normal, roughness/metal and occlusion maps where these are empty); terrain: `heightmap` (a picture, white highest: the ground spans the object's scale, x and z across, y the tallest hill) and `terrain_detail` (squares along each side); models: `animation`, `anim_speed`, `anim_loop`, `anim_blend` (seconds to crossfade into a new animation) |
| `Sprite3D` | a picture in 3D: faces the camera (`billboard`) or stands like a sign | `texture`, `width`, `height`, `color`, `billboard`, `unlit`, `solid` (a thin wall its size) |
| `Label3D` | text over a point in 3D (names over heads, signs) | `text`, `size` (screen pixels), `color`, `font` |
| `Particles3D` | fire, smoke, sparks, dust in 3D (plays in the editor too) | like Particles2D, with `direction_x/y/z`, metres and metres per second, and `glow` |
| `Camera3D` | what the game shows | `fov`, `near`, `far`, `current`; `ortho` (no perspective, `ortho_size` metres tall: strategy and puzzle views) |
| `Light3D` | a light | `type` (directional / point / spot), `color`, `energy`, `range`, `angle`, `shadows` (the first directional light with shadows on casts them, sharp near the camera and softer out to the Environment's `shadow_distance`); `softness` (a spot's edge), `falloff` (how light fades toward `range`: 2 natural), `specular` (highlight strength), `shadow_strength` (how dark), `shadow_bias` (below 0 = the project's) |
| `Body3D` | a physics object | like Body2D, plus `depth`, `vz`; `shape` box / sphere / capsule / hull (the outline of its first Mesh3D child's model: a barrel, a chair); `joint` adds ball (turns every way), `joint_z` and `joint_axis` (the x, y or z a hinge turns around), in metres |
| `Collider3D` | a 3D area that reports what enters it (triggers, pickups, damage zones) | `shape` (box / sphere / capsule / cylinder), `width`, `height`, `depth`, `radius`, `layer`, `mask` |
| `Environment` | the sky, ambient light, fog, shadows and glow | `sky_top`, `sky_horizon`, `ground`, `sky_texture` (a panorama), `ambient`, `ambient_energy`, `fog_color`, `fog_start`, `fog_end`, `shadow_distance` (how far shadows reach, in metres), `bloom` (glow around bright things, 0 = off), `bloom_threshold`; `sky_energy`, `fog_mode` (linear: `fog_start` to `fog_end`; exp: thickens by `fog_density`), `shadow_split` (how much of the shadow distance gets the sharp shadows); color, on top of the project's: `exposure`, `contrast`, `saturation`, `tint`, `vignette` |

Drag a model, picture or sound from the Assets panel into the blueprint view to make the right object
for it.

## Each object's own look

Every object that draws has look settings of its own (the **Look** section of the Inspector),
working on top of the project's graphics settings ([SETTINGS.md](SETTINGS.md)). Scripts change
them like any property: `self.opacity = 0.5`, `SET("Ghost", "blend", "add")`.

| Property | On | What it does |
|---|---|---|
| `opacity` | everything that draws, and UI | 1 solid, 0 invisible (it still runs and collides) |
| `modulate` | Object2D, Object3D, bodies | a color multiplied into the object and everything under it; its alpha fades the whole group |
| `blend` | sprites, tilemaps, 2D particles, meshes, Sprite3D | `normal`; `add` glows (fire, lasers, magic); `multiply` darkens (shadows, stains, tinted glass) |
| `filter` | sprites, tilemaps, particles, meshes, Sprite3D | `pixel` (blocky texels), `smooth`, or `project` (the project's setting) |
| `lit` | sprites, tilemaps, 2D particles; 3D particles | darkened by lighting; off keeps full brightness (it still draws in its own layer among the others) |
| `clickable` | sprites, labels, canvases, tile maps, colliders, bodies (2D); buttons | mouse events reach it (on_mouse_enter/leave, on_clicked, on_click_held, on_click_released; a Button's on_pressed). Nothing else: shown or hidden, solid or not, it's the same |
| `receive_shadows`, `cast_shadows` | meshes, Sprite3D | shadows fall on it / it casts them |
| `fog` | meshes, Sprite3D, 3D particles | the Environment's fog covers it |
| `on_top` | meshes, Sprite3D | drawn over everything, ignoring what's in front (markers, x-ray) |
| `sides` | Mesh3D | `front`, `both` (leaves, paper) or `auto` |
| `alpha_cut` | meshes, Sprite3D | texels less opaque than this are holes (fences, leaves) |
| `emissive`, `emissive_color` | Mesh3D, Sprite3D | glow on its own, in a color (bright with bloom) |
| `rim`, `rim_color` | Mesh3D | light around its edges as the camera sees it: an outline or backlight |
| `uv_offset_x/y`, `uv_scroll_x/y` | meshes, Sprite3D | shift the texture, or slide it every second (water, conveyor belts) |
| `draw_distance` | meshes, Sprite3D | not drawn beyond this many metres from the camera (0 = always) |

## Each body's own physics

On top of the project's physics settings, Body2D and Body3D have (the **Physics** section of the
Inspector), all changeable while the game runs:

| Property | What it does |
|---|---|
| `mass` | its mass (0 = from its size and `density`) |
| `friction`, `bounce` | grip, and bounciness (0 thud, 1 bounces back as high) |
| `gravity_scale` | multiplies gravity for it (0 floats, negative rises) |
| `linear_damping`, `angular_damping` | slows its movement / spinning over time, like air or water |
| `ccd` | `on`, `off` or `project`: continuous collision, so fast bodies can't pass through thin walls |
| `can_sleep` | may rest when still (cheaper); off keeps it always awake |
| `enabled` | off takes it out of physics until turned back on |
| `fixed_rotation` | never rotates from collisions |
| `lock_x`, `lock_y`, `lock_z` | never moves along that axis (rails, 2.5D games) |
| `spin` (2D), `spin_x/y/z` (3D) | how fast it spins, degrees per second: read it, or set it to spin the body |

## Collision layers

Bodies and colliders have `layer` (what they are) and `mask` (what they bump into or notice),
both as names: `layer` = `player`, `mask` = `world, enemies`. An empty `layer` is `default`
(which is also what tilemaps and level geometry are), and an empty `mask` means everything. Two
things touch only when each is in the other's mask. Some uses:

- enemies that walk through each other: their `layer` = `enemies`, `mask` = `default, player`;
- a ghost that floats through walls: `mask` = `player`;
- a pickup that only the player can take: the Collider2D's `mask` = `player`.

`RAYCAST` and `RAYCAST_3D` take the same kind of list (`layers`) to choose what a ray can hit; one more input, `TRUE`, makes them hit colliders (areas) too.

## Blueprints inside blueprints

Save any branch as its own `.jblueprint` (right-click → **Save branch as blueprint**), then drop that file
into other blueprints as many times as you like (drag it from the Assets panel into the blueprint view
or the Hierarchy, pick it under **+ Instance**, or right-click it → **Place in the current blueprint**):
every copy follows the original file. Blueprints go by their names, so no two can share one, even
in different folders. Dragging a blueprint onto the tabs at the top opens it in a tab of its own. Objects inside a
copy show greyed in the Hierarchy; select one and change it in the Inspector to change that copy
only (only the differences are saved). Right-click a copy → **Open its blueprint** to change them all,
or **Make local** to cut it loose from the file. `SPAWN("res://blueprints/enemy.jblueprint", x, y)` adds one while the game runs (right-click any
file in Assets → **Copy path** for the path to put in a script).

**Object types.** Switch on **Object type** on a blueprint's root (any blueprint but the main one) and it's offered in
**+ Object**, in a column of its own ("Your objects"), instead of **+ Instance**: a kind of object of your own.
Each one placed is still a copy of that blueprint, so changing the blueprint changes them all.

The **2D/3D** switch above the view makes the open blueprint a 2D or a 3D one (its root becomes an
Object2D or Object3D; undo turns it back).

## File formats

What GEX reads, by file ending. Drag any of them from Assets onto a property or into the view.

| Kind | Formats |
|---|---|
| Pictures (sprites, textures, icons) | PNG, JPEG, GIF (first frame), BMP, TGA, WebP, TIFF, ICO, QOI, DDS, HDR, EXR, PBM/PGM/PPM/PAM, farbfeld, SVG (drawn at its own size), Photoshop .psd (the flattened picture), Aseprite .aseprite/.ase (every frame as a sprite sheet, its tags as animations), and from a Source game .vtf and .vmt |
| 3D models (Mesh3D's `mesh`) | glTF (.glb, .gltf; with skeletons and animations), FBX (binary and text, 2011 or newer), COLLADA (.dae), Wavefront .obj, 3D Studio .3ds, STL, PLY, MagicaVoxel .vox (a voxel is 10 cm), and from a Source game .mdl models and .bsp maps |
| Sounds and music | WAV, MP3, MP2, OGG Vorbis, Opus, FLAC, AIFF, CAF, M4A/MP4 (AAC, ALAC), Matroska/WebM audio, and tracker music: .mod, .xm, .s3m, .it |

Only glTF models bring their animations; FBX and COLLADA models come in their rest pose. Models
keep their materials' colours and textures (textures packed inside an FBX too). FBX and COLLADA
files say their size and which way is up, and GEX uses that (metres, y up); STL, 3DS and VOX
files are turned z-up to y-up and kept in the file's own units.

