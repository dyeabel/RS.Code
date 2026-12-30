//! RS.Code: partial redraw on GPUs. A frame is drawn over what its buffer of
//! the swap chain already holds, and only where that differs.
//!
//! A flip-model swap chain hands its buffers out in turn and keeps what is in
//! them, so the buffer a frame is drawn into holds the frame shown
//! [`BUFFER_COUNT`] presents before. Each frame's primitives are compared with
//! the last frame's as `fast::partial` does ([`changes`]); what the buffer is
//! missing is what this frame changed and what the frames since its own did.
//! Those rectangles are cleared and drawn again, scissored, with only the
//! primitives that reach them, and the desktop compositor is told which
//! rectangles differ from the frame on screen.
//!
//! `fast::partial` keeps canvases of its own, whose copies cost a GPU as much
//! as drawing the window; nothing is copied here. A scroll moves no pixels:
//! what scrolled is damage. Drawn whole: the first frames in new buffers, a
//! frame holding a backdrop blur, a surface or nothing comparable, and one
//! whose damage is most of the window. Software adapters keep `fast::partial`.

use std::collections::VecDeque;

use anyhow::{Context as _, Result};
use gpui::{AtlasTextureKind, Scene, WindowBackgroundAppearance};
use gpui_util::collections::FxHashSet;
use windows::Win32::{
    Foundation::RECT,
    Graphics::{Direct3D11::ID3D11View, Dxgi::IDXGIAdapter1},
};
use windows_core::Interface;

use crate::D3D11Renderer;
use crate::directx_renderer::{BUFFER_COUNT, clear_color};
use crate::fast::partial::{Area, Scissor, Sig, TileKey, changes, merged, signatures};

/// Whether frames on `adapter` are drawn over their buffers: on a GPU.
/// `GPUI_PARTIAL_REDRAW=0` turns it off.
pub(crate) fn wanted(adapter: &IDXGIAdapter1) -> bool {
    if std::env::var("GPUI_PARTIAL_REDRAW").as_deref() == Ok("0") {
        return false;
    }
    // SAFETY: a query on a live adapter.
    unsafe { adapter.GetDesc1() }
        .is_ok_and(|desc| !crate::fast::occlusion::is_software_adapter(&desc))
}

/// What the buffers of one swap chain hold.
#[derive(Default)]
pub(crate) struct Buffers {
    size: (u32, u32),
    clear: [f32; 4],
    /// The last frame's primitives; `None` when it could not be compared.
    last: Option<Vec<Sig>>,
    /// What each of the last frames changed, the newest first; `None` where
    /// that is not known.
    changed: VecDeque<Option<Vec<Area>>>,
    /// The rectangles the last frame drew (`None`: all of it), for tests.
    #[cfg(test)]
    pub(crate) drawn: Option<Vec<RECT>>,
}

impl Buffers {
    /// Forgets what the buffers hold.
    pub(crate) fn reset(&mut self) {
        *self = Buffers::default();
    }

    /// What this frame changed on screen, and what its buffer is missing.
    fn compare(
        &self,
        sigs: Option<&[Sig]>,
        size: (u32, u32),
        clear: [f32; 4],
    ) -> (Option<Vec<Area>>, Option<Vec<Area>>) {
        let view = Area::window(size);
        let changed = match (&self.last, sigs) {
            (Some(old), Some(new)) if self.size == size && self.clear == clear => {
                changes(old, new, view)
            }
            _ => None,
        };
        let missing = changed.clone().and_then(|mut missing| {
            let since = BUFFER_COUNT - 1;
            if self.changed.len() < since {
                return None;
            }
            for earlier in self.changed.iter().take(since) {
                missing.extend(earlier.as_ref()?);
            }
            merged(missing, &view)
        });
        (changed, missing)
    }

    fn record(
        &mut self,
        sigs: Option<Vec<Sig>>,
        changed: Option<Vec<Area>>,
        size: (u32, u32),
        clear: [f32; 4],
    ) {
        self.size = size;
        self.clear = clear;
        self.last = sigs;
        self.changed.push_front(changed);
        self.changed.truncate(BUFFER_COUNT - 1);
    }
}

/// The window's buffers, on an adapter where frames are drawn over them.
#[derive(Default)]
pub(crate) struct WindowBuffers {
    pub(crate) on: bool,
    pub(crate) buffers: Buffers,
}

impl WindowBuffers {
    pub(crate) fn for_adapter(adapter: &IDXGIAdapter1) -> WindowBuffers {
        WindowBuffers {
            on: wanted(adapter),
            ..Default::default()
        }
    }
}

/// Starts a frame on all of the window's surfaces, which share the tiles
/// rasterized for it. Returns the atlas tiles uploaded since the last one.
pub(crate) fn begin_frame(renderer: &mut D3D11Renderer) -> Option<FxHashSet<TileKey>> {
    renderer.fast_frame.layers.rasterized.clear();
    renderer.atlas.take_uploads()
}

/// Draws and presents `scene` in place of `D3D11Renderer::draw`; `false` when
/// the frame is `draw`'s.
pub(crate) fn draw(
    renderer: &mut D3D11Renderer,
    scene: &Scene,
    background: WindowBackgroundAppearance,
) -> Result<bool> {
    if !renderer.fast_buffers.on {
        return Ok(false);
    }
    let uploaded = begin_frame(renderer);
    let changed = draw_window(renderer, scene, clear_color(background), uploaded.as_ref())?;
    renderer.present(changed.as_deref())?;
    Ok(true)
}

/// Draws `scene` into the window's own swap chain, as [`draw_over`].
pub(crate) fn draw_window(
    renderer: &mut D3D11Renderer,
    scene: &Scene,
    clear: [f32; 4],
    uploaded: Option<&FxHashSet<TileKey>>,
) -> Result<Option<Vec<RECT>>> {
    let mut buffers = std::mem::take(&mut renderer.fast_buffers.buffers);
    let changed = draw_over(renderer, &mut buffers, scene, clear, uploaded);
    renderer.fast_buffers.buffers = buffers;
    changed
}

/// Draws `scene` into the bound swap chain buffer, whose history is `buffers`.
/// Returns the rectangles that differ from the frame on screen, to present;
/// `None` for all of it (also when nothing differs: the frame was asked for).
pub(crate) fn draw_over(
    renderer: &mut D3D11Renderer,
    buffers: &mut Buffers,
    scene: &Scene,
    clear: [f32; 4],
    uploaded: Option<&FxHashSet<TileKey>>,
) -> Result<Option<Vec<RECT>>> {
    let changed = try_draw_over(renderer, buffers, scene, clear, uploaded);
    renderer.fast_frame.damage.clear();
    if changed.is_err() {
        // The buffer is half drawn.
        buffers.reset();
    }
    changed
}

fn try_draw_over(
    renderer: &mut D3D11Renderer,
    buffers: &mut Buffers,
    scene: &Scene,
    clear: [f32; 4],
    uploaded: Option<&FxHashSet<TileKey>>,
) -> Result<Option<Vec<RECT>>> {
    let size = (renderer.width, renderer.height);
    crate::fast::layers::raster::rasterize_tiles(renderer, scene)?;
    let sigs = uploaded
        .filter(|_| !crate::fast::backdrop_blur::has_backdrop_blur(scene))
        .and_then(|uploaded| {
            let rasterized = &renderer.fast_frame.layers.rasterized;
            signatures(
                scene,
                uploaded,
                &|id| {
                    id.kind == AtlasTextureKind::Polychrome
                        && crate::fast::dynamic_textures::view(id).is_some()
                },
                Some(&|texture, tile| {
                    gpui::decode_layer_tile(texture, tile)
                        .is_some_and(|tile| rasterized.contains(&tile))
                }),
            )
        });
    let (changed, missing) = buffers.compare(sigs.as_deref(), size, clear);
    let drawn = match missing {
        Some(missing) if draw_damage(renderer, scene, clear, &missing)? => {
            Some(missing.iter().map(Area::rect).collect::<Vec<_>>())
        }
        _ => {
            renderer.render_rasterized(scene, clear)?;
            None
        }
    };
    #[cfg(test)]
    {
        buffers.drawn = drawn.clone();
    }
    drop(drawn);
    let shown = changed
        .as_ref()
        .filter(|changed| !changed.is_empty())
        .map(|changed| changed.iter().map(Area::rect).collect());
    buffers.record(sigs, changed, size, clear);
    Ok(shown)
}

/// Draws `scene` again inside `damage`; `false`, with the buffer to be drawn
/// whole, when it cannot.
fn draw_damage(
    renderer: &mut D3D11Renderer,
    scene: &Scene,
    clear: [f32; 4],
    damage: &[Area],
) -> Result<bool> {
    if damage.is_empty() {
        return Ok(true);
    }
    let devices = renderer.devices.as_ref().context("devices missing")?;
    let (device, context) = (devices.device.clone(), devices.device_context.clone());
    // `ClearView` clears the damage alone.
    let Some(context1) = devices.device_context1.clone() else {
        return Ok(false);
    };
    let rects: Vec<RECT> = damage.iter().map(Area::rect).collect();
    renderer.pre_draw(None, gpui::quad_depth_scale(scene.quads.len()))?;
    let view = renderer
        .resources
        .as_ref()
        .and_then(|resources| resources.render_target_view.as_ref())
        .context("missing render target view")?
        .cast::<ID3D11View>()?;
    // SAFETY: a live view on the device's thread; the rectangles lie within it.
    unsafe { context1.ClearView(&view, &clear, Some(&rects)) };
    let _scissor = Scissor::on(&device, &context)?;
    renderer.upload_scene_buffers(scene)?;
    renderer.fast_frame.damage = rects;
    let drawn = crate::fast::frame::draw_batches(renderer, scene);
    renderer.fast_frame.damage.clear();
    drawn
}

#[cfg(test)]
#[path = "buffer_age_tests.rs"]
mod tests;
