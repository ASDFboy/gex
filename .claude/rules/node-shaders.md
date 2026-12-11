---
paths:
  - "crates/gex-core/src/shader_graph.rs"
  - "crates/gex-editor/src/shader_ui.rs"
  - "crates/gex-render/**"
---

# Node shaders

- `.jshader` (gex-core `shader_graph`: graph → WGSL; the renderer reads it wherever a .wgsl goes). Editor: `shader_ui.rs`. Must feel like the rest of GEX; Unreal-like boxes and wires.
- Styling: theme colours only (no hard-coded RGB); canvas = blueprint view gradient + grid; boxes = palette window/edge/shadow, header strip with the group's colour as a thin top bar; box list = hierarchy-like rows in a glass "Boxes" panel (click adds, drag onto the canvas places); WGSL and Preview in glass panels.
