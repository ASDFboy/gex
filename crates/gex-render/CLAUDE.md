# gex-render

wgpu renderer: draws a `RenderList` (gex-core `render.rs`) into an offscreen texture; the editor and the player show it. Tests: `cargo test --release -p gex-render` (shaders are checked as valid WGSL). Shaders: `shaders.wgsl`, `shadow.wgsl`; node shaders come from gex-core `shader_graph`.

- Nothing here may redraw on its own: frames are drawn only when the editor repaints or a game runs.
- Pictures load on other threads (`loader.rs`): never decode a big texture in the frame.
