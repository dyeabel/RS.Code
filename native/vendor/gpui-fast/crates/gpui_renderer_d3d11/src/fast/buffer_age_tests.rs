//! Frames drawn over the buffers of a hidden window's swap chain, compared
//! with the same frames drawn whole.

use std::borrow::Cow;
use std::rc::Rc;
use std::sync::{Arc, atomic::AtomicBool};

use gpui::{
    AtlasKey, AtlasTextureId, AtlasTextureKind, AtlasTile, Bounds, CompositionSurfaceId,
    ContentMask, Corners, DevicePixels, FontId, GlyphId, Hsla, LayerFrame, LayerKey,
    MonochromeSprite, PlatformAtlas, PlatformCompositionSurface, PlatformCompositionSurfaceContent,
    PolychromeSprite, Quad, RenderGlyphParams, Rgba, ScaledPixels, Scene, TileCoord, TileId,
    TransformationMatrix, WindowBackgroundAppearance, layer_tile_id, layer_tile_texture_id, point,
    px, rgba, size,
};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP,
};
use windows::core::w;

use super::{Buffers, begin_frame, draw_window};
use crate::directx_devices::DirectXDevices;
use crate::directx_renderer::{BUFFER_COUNT, clear_color};
use crate::fast::composition::{self, SurfaceFrame};
use crate::fast::partial::Area;
use crate::{D3D11Renderer, FontRenderingParams};

const WIDTH: i32 = 800;
const HEIGHT: i32 = 600;
const ROW: f32 = 22.;

struct TestWindow {
    hwnd: HWND,
    renderer: D3D11Renderer,
}

impl TestWindow {
    /// A hidden window drawn over its buffers, or `None` without a GPU.
    fn new(disable_direct_composition: bool) -> Option<TestWindow> {
        let devices = DirectXDevices::new().ok()?;
        if !super::wanted(&devices.adapter) {
            return None;
        }
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("Static"),
                w!(""),
                WS_POPUP,
                0,
                0,
                WIDTH,
                HEIGHT,
                None,
                None,
                None,
                None,
            )
        }
        .expect("window");
        let font = FontRenderingParams {
            gamma_ratios: [0.0; 4],
            grayscale_enhanced_contrast: 0.0,
            subpixel_enhanced_contrast: 0.0,
            is_bgr: false,
        };
        let mut renderer = D3D11Renderer::new(
            hwnd,
            &devices,
            disable_direct_composition,
            font,
            Arc::new(AtomicBool::new(false)),
        )
        .expect("renderer");
        renderer.resize(size(DevicePixels(WIDTH), DevicePixels(HEIGHT)));
        Some(TestWindow { hwnd, renderer })
    }

    fn glyphs(&self, shade: u8) -> Vec<AtlasTile> {
        (1..8).map(|glyph| self.glyph(glyph, shade)).collect()
    }

    fn glyph(&self, glyph: u32, shade: u8) -> AtlasTile {
        let key = glyph_key(glyph);
        let bytes: Vec<u8> = (0..16 * 16)
            .map(|i| (i * 37 + glyph as usize * 5) as u8 ^ shade)
            .collect();
        self.renderer
            .atlas
            .get_or_insert_with(key, &mut || {
                Ok(Some((
                    size(DevicePixels(16), DevicePixels(16)),
                    Cow::Owned(bytes.clone()),
                )))
            })
            .expect("glyph uploaded")
            .expect("glyph tile")
    }

    /// Draws `scene` as the next frame and returns the rectangles drawn
    /// (`None`: the whole window), those presented, and the buffer's pixels.
    fn frame(&mut self, scene: &Scene) -> (Option<Vec<RECT>>, Option<Vec<RECT>>, Vec<u8>) {
        let uploaded = begin_frame(&mut self.renderer);
        let clear = clear_color(WindowBackgroundAppearance::Opaque);
        let shown =
            draw_window(&mut self.renderer, scene, clear, uploaded.as_ref()).expect("frame drawn");
        let pixels = self.renderer.read_render_target().expect("pixels");
        self.renderer.present(shown.as_deref()).expect("presented");
        let drawn = self.renderer.fast_buffers.buffers.drawn.clone();
        (drawn, shown, pixels.into_raw())
    }

    fn whole(&mut self, scene: &Scene) -> Vec<u8> {
        let clear = clear_color(WindowBackgroundAppearance::Opaque);
        self.renderer.render(scene, clear).expect("drawn whole");
        self.renderer
            .read_render_target()
            .expect("pixels")
            .into_raw()
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

fn glyph_key(glyph: u32) -> AtlasKey {
    AtlasKey::Glyph(RenderGlyphParams {
        font_id: FontId(9_999),
        glyph_id: GlyphId(glyph),
        font_size: px(12.),
        subpixel_variant: point(0, 0),
        scale_factor: 1.,
        is_emoji: false,
        subpixel_rendering: false,
        dilation: 0,
    })
}

/// A window drawn over its buffers and one drawn whole, their atlases alike.
fn windows(disable_direct_composition: bool) -> Option<(TestWindow, TestWindow)> {
    let windows = (
        TestWindow::new(disable_direct_composition)?,
        TestWindow::new(disable_direct_composition)?,
    );
    assert_eq!(windows.0.glyphs(0), windows.1.glyphs(0));
    Some(windows)
}

fn sp(x: f32, y: f32, w: f32, h: f32) -> Bounds<ScaledPixels> {
    Bounds {
        origin: point(ScaledPixels(x), ScaledPixels(y)),
        size: size(ScaledPixels(w), ScaledPixels(h)),
    }
}

fn quad(bounds: Bounds<ScaledPixels>, color: u32) -> Quad {
    Quad {
        bounds,
        content_mask: ContentMask {
            bounds: sp(0., 0., WIDTH as f32, HEIGHT as f32),
        },
        background: Hsla::from(rgba(color)).into(),
        ..Default::default()
    }
}

fn text(scene: &mut Scene, tiles: &[AtlasTile], x: f32, y: f32, length: usize) {
    for i in 0..length {
        scene.insert_primitive(MonochromeSprite {
            order: 0,
            animation: Default::default(),
            bounds: sp(x + 8. * i as f32, y, 16., 16.),
            content_mask: ContentMask {
                bounds: sp(0., 0., WIDTH as f32, HEIGHT as f32),
            },
            color: Hsla::from(rgba(0xccccccff)),
            tile: tiles[i % tiles.len()],
            transformation: TransformationMatrix::unit(),
        });
    }
}

/// A side bar of rows, the row `hovered` over a background, beside an editor.
fn side_bar(tiles: &[AtlasTile], hovered: usize) -> Scene {
    let mut scene = Scene::default();
    scene.insert_primitive(quad(sp(0., 0., 800., 600.), 0x1f1f1fff));
    scene.insert_primitive(quad(sp(0., 0., 240., 600.), 0x181818ff));
    scene.insert_primitive(quad(sp(0., ROW * hovered as f32, 240., ROW), 0x2a2d2eff));
    for row in 0..27 {
        text(&mut scene, tiles, 20., ROW * row as f32 + 3., 20);
        text(&mut scene, tiles, 260., ROW * row as f32 + 3., 50);
    }
    scene.finish();
    scene
}

fn row(row: i32) -> RECT {
    RECT {
        left: 0,
        top: 22 * row,
        right: 240,
        bottom: 22 * (row + 1),
    }
}

fn sorted(rects: Option<Vec<RECT>>) -> Vec<(i32, i32, i32, i32)> {
    let mut rects: Vec<_> = rects
        .expect("not the whole window")
        .iter()
        .map(|r| (r.top, r.left, r.right, r.bottom))
        .collect();
    rects.sort();
    rects
}

fn assert_same(actual: &[u8], expected: &[u8], frame: usize) {
    let differing = actual
        .chunks(4)
        .zip(expected.chunks(4))
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(differing, 0, "pixels differ in frame {frame}");
}

#[test]
fn a_hover_draws_and_presents_only_its_rows() {
    for disable_direct_composition in [true, false] {
        let Some((mut window, mut whole)) = windows(disable_direct_composition) else {
            eprintln!("skipped: no GPU");
            return;
        };
        let tiles = window.glyphs(0);
        let hovered = [1usize, 3, 5, 9, 13, 17, 17, 2];
        for (n, &at) in hovered.iter().enumerate() {
            let scene = side_bar(&tiles, at);
            let (drawn, shown, pixels) = window.frame(&scene);
            assert_same(&pixels, &whole.whole(&scene), n);
            if n < BUFFER_COUNT {
                assert!(drawn.is_none(), "frame {n} drawn into a new buffer");
                continue;
            }
            // The buffer misses this frame's rows and those of the frames since
            // it was shown.
            let mut missing: Vec<RECT> = hovered[n - BUFFER_COUNT..=n]
                .iter()
                .map(|&at| row(at as i32))
                .collect();
            missing.sort_by_key(|r| r.top);
            missing.dedup();
            assert_eq!(sorted(drawn), sorted(Some(missing)), "drawn in frame {n}");
            if hovered[n - 1] == at {
                assert!(shown.is_none(), "an unchanged frame is presented whole");
            } else {
                let both = vec![row(hovered[n - 1] as i32), row(at as i32)];
                assert_eq!(sorted(shown), sorted(Some(both)), "shown in frame {n}");
            }
        }
    }
}

#[test]
fn a_tile_uploaded_again_and_a_resize_are_drawn() {
    let Some((mut window, mut whole)) = windows(true) else {
        eprintln!("skipped: no GPU");
        return;
    };
    let tiles = window.glyphs(0);
    let scene = side_bar(&tiles, 4);
    for _ in 0..2 * BUFFER_COUNT {
        window.frame(&scene);
    }
    let (drawn, _, _) = window.frame(&scene);
    assert_eq!(drawn, Some(vec![]));

    // The same place in the atlas shows another glyph from here on.
    for window in [&window, &whole] {
        window.renderer.atlas.remove(&glyph_key(7));
        assert_eq!(window.glyph(7, 0xff), tiles[6]);
    }
    for n in 0..BUFFER_COUNT + 1 {
        let (_, _, pixels) = window.frame(&scene);
        assert_same(&pixels, &whole.whole(&scene), n);
    }

    window
        .renderer
        .resize(size(DevicePixels(WIDTH - 10), DevicePixels(HEIGHT)));
    whole
        .renderer
        .resize(size(DevicePixels(WIDTH - 10), DevicePixels(HEIGHT)));
    for n in 0..BUFFER_COUNT + 1 {
        let (drawn, _, pixels) = window.frame(&scene);
        assert_same(&pixels, &whole.whole(&scene), n);
        assert_eq!(drawn.is_none(), n < BUFFER_COUNT);
    }
}

/// Adds `content` drawn through `bounds` rounded by `radius`, the `n`th such
/// clip of `scene`.
fn rounded_clip(
    scene: &mut Scene,
    n: u32,
    bounds: Bounds<ScaledPixels>,
    radius: f32,
    mut content: Scene,
) {
    let frame = |key, background, content| LayerFrame {
        key: LayerKey(key),
        generation: 1,
        background,
        tile_size: 0,
        content,
        dirty_tiles: Vec::new(),
    };
    let vertical = Rgba {
        r: radius,
        g: radius,
        b: radius,
        a: radius,
    };
    content
        .layers
        .frames
        .push(frame(u32::MAX, vertical, Rc::new(Scene::default()).into()));
    content.finish();
    scene.insert_primitive(PolychromeSprite {
        order: 0,
        pad: 0,
        grayscale: false.into(),
        opacity: 1.,
        bounds,
        content_mask: ContentMask { bounds },
        corner_radii: Corners::all(ScaledPixels(radius)),
        tile: AtlasTile {
            texture_id: AtlasTextureId {
                index: 0xF100_0000 + n,
                kind: AtlasTextureKind::Polychrome,
            },
            tile_id: TileId(0),
            padding: 0,
            bounds: Default::default(),
        },
    });
    let key = 0x0100_0000 + n;
    let content = Rc::new(content).into();
    scene
        .layers
        .frames
        .push(frame(key, Rgba::default(), content));
}

/// The side bar and the editor as rounded parts, the rows in a clip of their
/// own, and a caret in the editor when `caret`.
fn rounded_parts(tiles: &[AtlasTile], hovered: usize, caret: bool) -> Scene {
    let mut rows = Scene::default();
    rows.insert_primitive(quad(sp(0., ROW * hovered as f32, 240., ROW), 0x2a2d2eff));
    for row in 0..27 {
        text(&mut rows, tiles, 20., ROW * row as f32 + 3., 20);
    }
    let mut side_bar = Scene::default();
    side_bar.insert_primitive(quad(sp(0., 0., 240., 600.), 0x181818ff));
    rounded_clip(&mut side_bar, 7, sp(0., 0., 240., 600.), 6., rows);
    let mut editor = Scene::default();
    editor.insert_primitive(quad(sp(250., 0., 550., 600.), 0x121314ff));
    for row in 0..27 {
        text(&mut editor, tiles, 260., ROW * row as f32 + 3., 50);
    }
    if caret {
        editor.insert_primitive(quad(sp(300., 88., 2., 22.), 0xaeafadff));
    }
    let mut scene = Scene::default();
    scene.insert_primitive(quad(sp(0., 0., 800., 600.), 0x1f1f1fff));
    rounded_clip(&mut scene, 1, sp(0., 0., 240., 600.), 12., side_bar);
    rounded_clip(&mut scene, 2, sp(250., 0., 550., 600.), 12., editor);
    scene.finish();
    scene
}

#[test]
fn a_change_in_a_rounded_part_draws_only_itself() {
    let Some((mut window, mut whole)) = windows(true) else {
        eprintln!("skipped: no GPU");
        return;
    };
    let tiles = window.glyphs(0);
    let frames = [
        (1, false),
        (1, false),
        (1, false),
        (1, true),
        (1, false),
        (0, false),
        (26, false),
        (26, false),
        (26, false),
    ];
    let caret = (88, 300, 302, 110);
    let edges = |at: i32| (22 * at, 0, 240, (22 * (at + 1)).min(600));
    let mut drawn_in = Vec::new();
    for (n, (hovered, caret)) in frames.into_iter().enumerate() {
        let scene = rounded_parts(&tiles, hovered, caret);
        let (drawn, _, pixels) = window.frame(&scene);
        assert_same(&pixels, &whole.whole(&scene), n);
        drawn_in.push(drawn);
    }
    let drawn_in: Vec<_> = drawn_in.split_off(3).into_iter().map(sorted).collect();
    assert_eq!(drawn_in[0], [caret]);
    assert_eq!(drawn_in[1], [caret]);
    // Rows 0 and 1 touch, and are drawn as one.
    let first_two = (0, 0, 240, 44);
    assert_eq!(drawn_in[2], [first_two, caret]);
    assert_eq!(drawn_in[3], [first_two, caret, edges(26)]);
}

/// The side bar scrolled: its rows are in a scroll layer's tile.
fn scrolled_side_bar(tiles: &[AtlasTile], hovered: usize, generation: u64) -> Scene {
    let key = LayerKey(3);
    let tile = TileCoord { x: 0, y: 0 };
    let mut content = Scene::default();
    content.insert_primitive(quad(sp(0., ROW * hovered as f32, 240., ROW), 0x2a2d2eff));
    for row in 0..20 {
        text(&mut content, tiles, 20., ROW * row as f32 + 3., 20);
    }
    content.finish();
    let mut scene = Scene::default();
    scene.insert_primitive(quad(sp(0., 0., 800., 600.), 0x1f1f1fff));
    scene.insert_primitive(PolychromeSprite {
        order: 0,
        pad: 0,
        grayscale: false.into(),
        opacity: 1.,
        bounds: sp(0., 0., 512., 512.),
        content_mask: ContentMask {
            bounds: sp(0., 0., 240., 440.),
        },
        corner_radii: Corners::default(),
        tile: AtlasTile {
            texture_id: layer_tile_texture_id(key),
            tile_id: layer_tile_id(tile),
            padding: 0,
            bounds: Bounds {
                origin: point(DevicePixels(0), DevicePixels(0)),
                size: size(DevicePixels(512), DevicePixels(512)),
            },
        },
    });
    text(&mut scene, tiles, 260., 100., 50);
    scene.layers.frames.push(LayerFrame {
        key,
        generation,
        background: rgba(0x181818ff),
        tile_size: 512,
        content: Rc::new(content).into(),
        dirty_tiles: vec![tile],
    });
    scene.finish();
    scene
}

#[test]
fn a_hover_in_a_scroll_layer_draws_its_tile() {
    let Some((mut window, mut whole)) = windows(true) else {
        eprintln!("skipped: no GPU");
        return;
    };
    let tiles = window.glyphs(0);
    for (n, at) in [1usize, 2, 3, 4, 5, 6].into_iter().enumerate() {
        let scene = scrolled_side_bar(&tiles, at, n as u64 + 1);
        let (drawn, _, pixels) = window.frame(&scene);
        assert_same(&pixels, &whole.whole(&scene), n);
        if n >= BUFFER_COUNT {
            // The tile through its clip, a pixel of antialiasing within it.
            assert_eq!(sorted(drawn), [(0, 0, 240, 440)]);
        }
    }
    // Nothing rasterized anew: nothing drawn once every buffer has it.
    let scene = scrolled_side_bar(&tiles, 6, 6);
    let last = (0..BUFFER_COUNT)
        .map(|_| window.frame(&scene).0)
        .last()
        .flatten();
    assert_eq!(last, Some(vec![]));
}

#[test]
fn a_whole_frame_leaves_the_other_buffers_missing_all_of_it() {
    let view = (100, 100);
    let area = Area::window((10, 10));
    let mut buffers = Buffers::default();
    let clear = [1.0; 4];
    let missing = |buffers: &Buffers| buffers.compare(Some(&[]), view, clear).1;
    for changed in [None, Some(vec![area]), Some(vec![])] {
        assert_eq!(missing(&buffers), None);
        buffers.record(Some(Vec::new()), changed, view, clear);
    }
    assert_eq!(missing(&buffers), Some(vec![area]));
    assert_eq!(buffers.compare(Some(&[]), view, [0.0; 4]), (None, None));
    assert_eq!(buffers.compare(None, view, clear), (None, None));
}

/// With a native view in the window, GPUI draws on two surfaces: each has
/// buffers of its own and is drawn only where its own content changed.
#[test]
fn surfaces_of_a_composed_window_draw_only_their_changes() {
    let Some((mut window, mut whole)) = windows(false) else {
        eprintln!("skipped: no GPU");
        return;
    };
    let tiles = window.glyphs(0);
    let mut ids = slotmap::SlotMap::<CompositionSurfaceId, ()>::with_key();
    let (base, overlay) = (ids.insert(()), ids.insert(()));
    let surfaces = [base, overlay].map(|id| PlatformCompositionSurface {
        id,
        parent: None,
        window_origin: Default::default(),
        parent_origin: Default::default(),
        window_bounds: None,
        content: PlatformCompositionSurfaceContent::Gpui,
    });
    composition::set_composition_order(&mut window.renderer, &surfaces).expect("ordered");
    let menu = |item: usize| {
        let mut scene = Scene::default();
        scene.insert_primitive(quad(sp(300., 0., 200., 220.), 0x252526f0));
        scene.insert_primitive(quad(sp(300., ROW * item as f32, 200., ROW), 0x04395eff));
        text(&mut scene, &tiles, 310., ROW * item as f32 + 3., 12);
        scene.finish();
        scene
    };
    let item = |n: i32| (22 * n, 300, 500, 22 * (n + 1));
    let hovered = [
        (1, 2),
        (1, 2),
        (1, 2),
        (1, 2),
        (5, 2),
        (5, 2),
        (5, 2),
        (5, 8),
    ];
    let mut drawn_in = Vec::new();
    for (n, (row, item)) in hovered.into_iter().enumerate() {
        let (below, above) = (side_bar(&tiles, row), menu(item));
        let renderer = &mut window.renderer;
        let mut frame = SurfaceFrame::new(renderer, base, WindowBackgroundAppearance::Opaque);
        frame.draw(renderer, base, &below).expect("base drawn");
        frame
            .draw(renderer, overlay, &above)
            .expect("overlay drawn");
        let base_pixels = renderer.read_render_target().expect("pixels").into_raw();
        let overlay_pixels = composition::read_overlay(renderer, overlay)
            .expect("pixels")
            .into_raw();
        frame.present(renderer).expect("presented");
        assert_same(&base_pixels, &whole.whole(&below), n);
        let clear = clear_color(WindowBackgroundAppearance::Transparent);
        whole.renderer.render(&above, clear).expect("drawn whole");
        let expected = whole.renderer.read_render_target().expect("pixels");
        assert_same(&overlay_pixels, &expected.into_raw(), n);
        let base_drawn = renderer.fast_buffers.buffers.drawn.clone();
        let overlay_drawn = composition::overlay_buffers(renderer, overlay)
            .expect("overlay")
            .drawn
            .clone();
        drawn_in.push((base_drawn, overlay_drawn));
    }
    let drawn_in: Vec<_> = drawn_in
        .split_off(BUFFER_COUNT)
        .into_iter()
        .map(|(base, overlay)| (sorted(base), sorted(overlay)))
        .collect();
    let rows = |rows: &[i32]| sorted(Some(rows.iter().map(|&at| row(at)).collect()));
    assert_eq!(drawn_in[0], (vec![], vec![]));
    assert_eq!(drawn_in[1], (rows(&[1, 5]), vec![]));
    assert_eq!(drawn_in[2], (rows(&[1, 5]), vec![]));
    assert_eq!(drawn_in[3], (rows(&[1, 5]), vec![]));
    assert_eq!(drawn_in[4], (vec![], vec![item(2), item(8)]));
}
