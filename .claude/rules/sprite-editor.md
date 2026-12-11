---
paths:
  - "crates/gex-editor/src/pixel*"
  - "crates/gex-editor/src/pixel/**"
  - "crates/gex-editor/src/sprites.rs"
  - "crates/gex-assets/src/aseprite.rs"
---

# Sprite editor

- UI, tools and keyboard shortcuts should match Aseprite closely (the owner's pixel-art workflow). Edits standard image formats and .aseprite; no custom formats.
- Done: Aseprite layout, keys, most tools (incl. polygon, curve, blur/jumble, text, polygonal lasso, slice), inks, brush type, tilemap layers.
- Slices mean picture parts: a Sprite2D shows one by name (`part`), nine-slice edges become its slice; kept as Aseprite slices or in .sprite settings.
- Slices: PictureSettings.parts, Sprite2D `part`. Tilemap layers: Layer.tiles; cels stay pixels, `Doc::retile` keeps them tiles; File → use on a TileMap2D.
