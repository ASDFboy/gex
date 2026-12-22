---
paths:
  - "crates/gex-core/**"
  - "crates/gex-script/**"
  - "crates/gex-render/**"
  - "crates/gex-player/**"
  - "crates/gex-editor/src/viewport*"
  - "crates/gex-editor/src/gizmo*"
  - "crates/gex-editor/src/state/**"
  - "crates/gex-editor/src/state.rs"
  - "crates/gex-editor/src/panels/**"
---

# Objects, origin and instances

## Origin (2D and 3D)
- An object's origin is a point of its own picture/box, in pixels (metres in 3D) from its top-left corner. That point sits at the object's position.
- The object turns and scales around its origin. Move/rotate/scale handles, the selection marker and script wires sit on it.
- Children are placed from the parent's origin point; the parent's origin does not move its children. Example: parent at 0,0 with origin 0,0; a 10x10 sprite at 0,0 with origin 5,5 looks centered on the parent.
- Origin has its own rotation (`origin_rotation`): children are placed turned by it; the object's own drawing doesn't turn.
- No "Centered" switch and no pivot_x/pivot_y: the origin replaces them. New sprites and 2D shapes start with the origin in the middle (16,16 for 32x32). Resizing keeps the origin's relative place.
- Inspector: a nine-point picker next to the origin fields (opens on hover) sets corners/edges/middle.
- Toolbar: an Object / Origin switch (default Object). In Origin mode, Move and Rotate move/turn the origin (drawing stays put, children follow); no Scale.
- Old blueprints (format < 2) are converted on load so nothing moves.

## Objects
- One switch, one job. Never tie features to another switch (the owner calls this out): `visible` only decides drawing (hidden things still collide, get mouse events, emit particles, run); `clickable` (every 2D object with an area, and Button) only decides mouse events; `lit` only decides lighting (2D sprites are lit per sprite in the shader, so unlit ones keep their layer); `solid`/`collision` only collision; Particles3D `glow` only bloom, `lit` only lighting. `disabled` (UI) is greyed + unusable, as UI toolkits mean it.
- Tile maps' cells are counted from where they're drawn (`content_matrix`, i.e. from the origin), everywhere: painting, TILE_AT, FIND_PATH, solids.
- Autotile (`gex_core::autotile`): TileMap2D `autotile` off (default) / simple (first type, 4 sides) / complex (many types, 4 or 8 sides each, per pair: edge / no edge / own tiles). `tiles` stay plain ids and a cell's type is the type its tile belongs to, so games and drawing cost nothing; tiles are picked again only on a change (painting, SET_TERRAIN, setup). SET_TILE and a single painted tile never change the cell they set. Types live as text in `terrains` (hidden from the property list, edited under Tiles: panels/tiles.rs). 8-side layout = Godot's 12x4 3x3-minimal template.
- Solid: Sprite2D, Canvas2D (`solid` + `solid_shape`), TileMap2D, Sprite3D (`solid`, thin box), Mesh3D (`collision`). Objects without a shape can't be solid.
- Object types: root prop `editor_object_type` (inspector switch on non-main blueprints' roots) puts the blueprint in + Object's "Your objects" column (2D/3D filtered like kinds) instead of + Instance; placing one makes an instance.
- Inspector: 3D rotations are yaw (y), pitch (x), roll (z); "Origin Rotation".
- Collider shapes: Collider2D `shape` box (default) / circle (`radius`) / capsule (`height` + `radius`, standing up) / polygon (`points`, pixels from the top-left of its width x height box; empty: a triangle; concave OK; owner wants both ways: typed in Properties and dragged in the view — poly_edit.rs: corner handles drag, edge dots add, double-click removes, min 3). Collider3D box / sphere / capsule / cylinder. One sizing rule for every shape (gex_core::shapes): hits, areas (non-box ones checked exactly with parry), outlines and the origin box all come from it. Outlines show the real shape (circles, capsules, spheres too, Body2D/3D included).
- Collider outline colour: view toolbar colour button (ViewTools.collider_color), editor and play.
- Undo: a viewport drag is one step (`begin_change`/`end_change`); a click with no move makes no step and keeps redo.

## Instances
- An instance (and each object inside one) follows its blueprint in everything not set on it; what's set on it (Object::overridden: property names, `@position` and the other transform parts, `@visible`) stays until reset with the undo-arrow button beside it in Properties. Edits mark what they change (state/overrides.rs compares with the undo step from before). Format 3 writes only the set transform parts (`placed`); older files' whole instance transforms keep the parts that differ from the blueprint, as set.

## UI
- `anchored` (every UI kind with `anchor`, default off) pins it and what's under it to the window edge its anchor names when more than the design size shows (scale mode expand): `render::pin_to_window` at paint time (player and editor's game camera). The owner chose a per-object switch, not always-on.
