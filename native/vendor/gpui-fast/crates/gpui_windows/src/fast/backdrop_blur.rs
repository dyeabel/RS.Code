//! Backdrop blur (CSS `backdrop-filter: blur()`) on Direct3D 11, as
//! `gpui_apple`'s Metal renderer draws it: what the frame drew so far beneath
//! the element (and a margin around it, for the blur's reach) is copied out of
//! the render target, halved until the blur's sigma is at most 4 as Skia does,
//! blurred with a separable gaussian, and drawn back clipped to the element's
//! rounded rect under its tint.
//!
//! VSRustium: gpui-fast drew the tint alone on Windows (`paint_backdrop_blur`
//! fell back to a quad), so `workbench.modernUIFrostedGlassOpacity` only made
//! menus see-through, with the text behind them sharp.
//!
//! The blur reads what was drawn before it, so a frame with a backdrop blur is
//! drawn in paint order: no opaque quad pre-pass, no depth buffer, no overdraw
//! culling and no partial redraw (`fast::frame::draw_batches`,
//! `fast::partial::draw`).

use std::{ffi::c_void, mem, slice};

use anyhow::{Context as _, Result};
use gpui::{PolychromeSprite, Rgba, Scene, backdrop_blur_radius, backdrop_tint};
use windows::{
    Win32::Graphics::{
        Direct3D::{
            D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
            Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile},
            ID3DBlob,
        },
        Direct3D11::{
            D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE,
            D3D11_BLEND_DESC, D3D11_BLEND_INV_SRC_ALPHA, D3D11_BLEND_ONE, D3D11_BLEND_OP_ADD,
            D3D11_BOX, D3D11_BUFFER_DESC, D3D11_COLOR_WRITE_ENABLE_ALL, D3D11_CPU_ACCESS_WRITE,
            D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_MAP_WRITE_DISCARD, D3D11_MAPPED_SUBRESOURCE,
            D3D11_RENDER_TARGET_BLEND_DESC, D3D11_SAMPLER_DESC, D3D11_TEXTURE_ADDRESS_CLAMP,
            D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_DYNAMIC, D3D11_VIEWPORT,
            ID3D11BlendState, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext,
            ID3D11PixelShader, ID3D11RenderTargetView, ID3D11Resource, ID3D11SamplerState,
            ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11VertexShader,
        },
        Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC},
    },
    core::{Interface as _, PCSTR, s},
};

/// Skia blurs with a sigma of at most 4; a larger blur halves the backdrop first.
const MAX_SIGMA: f32 = 4.0;
const MAX_LEVELS: u32 = 5;
/// Scratch textures kept for reuse, least recently used first.
const MAX_CACHED_TEXTURES: usize = 12;

const SHADER: &str = r#"
cbuffer Params : register(b3) {
    float4 dest;     // the quad drawn, in render target pixels: x, y, width, height
    float4 source;   // the source rect it samples, in uv: x, y, width, height
    float4 step;     // the source's texel size (xy) and the blur direction (zw)
    float4 tint;     // straight alpha
    float4 radii;    // top left, top right, bottom right, bottom left
    float4 bounds;   // the element: x, y, width, height
    float4 clip;     // the content mask: left, top, right, bottom
    float4 target;   // the render target's width and height, the sigma, the taps
};
Texture2D source_texture : register(t0);
SamplerState linear_sampler : register(s0);

struct Fragment {
    float4 position : SV_Position;
    float2 uv : TEXCOORD0;
};

Fragment blur_vertex(uint id : SV_VertexID) {
    float2 corner = float2(id & 1, id >> 1);
    float2 pixel = dest.xy + corner * dest.zw;
    Fragment output;
    output.position = float4(pixel.x / target.x * 2.0 - 1.0, 1.0 - pixel.y / target.y * 2.0, 0.0, 1.0);
    output.uv = source.xy + corner * source.zw;
    return output;
}

// A bilinear sample at the center of each 2x2 block: the half size image.
float4 downscale_fragment(Fragment input) : SV_Target {
    return source_texture.Sample(linear_sampler, input.uv);
}

float4 blur_fragment(Fragment input) : SV_Target {
    float sigma = target.z;
    int taps = (int)target.w;
    float4 sum = 0.0;
    float weights = 0.0;
    [loop]
    for (int k = -taps; k <= taps; k++) {
        float weight = exp(-(float)(k * k) / (2.0 * sigma * sigma));
        sum += weight * source_texture.Sample(linear_sampler, input.uv + k * step.xy * step.zw);
        weights += weight;
    }
    return sum / weights;
}

float rounded_rect_coverage(float2 pixel) {
    float2 half_size = bounds.zw * 0.5;
    float2 offset = pixel - (bounds.xy + half_size);
    float radius = offset.x < 0.0 ? (offset.y < 0.0 ? radii.x : radii.w) : (offset.y < 0.0 ? radii.y : radii.z);
    float2 q = abs(offset) - half_size + radius;
    float distance = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - radius;
    return saturate(0.5 - distance);
}

// The blurred backdrop under the tint, antialiased to the rounded rect, premultiplied.
float4 composite_fragment(Fragment input) : SV_Target {
    float2 pixel = input.position.xy;
    if (pixel.x < clip.x || pixel.y < clip.y || pixel.x > clip.z || pixel.y > clip.w) {
        discard;
    }
    float coverage = rounded_rect_coverage(pixel);
    float3 color = lerp(source_texture.Sample(linear_sampler, input.uv).rgb, tint.rgb, tint.a);
    return float4(color * coverage, coverage);
}
"#;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Params {
    dest: [f32; 4],
    source: [f32; 4],
    step: [f32; 4],
    tint: [f32; 4],
    radii: [f32; 4],
    bounds: [f32; 4],
    clip: [f32; 4],
    target: [f32; 4],
}

struct Scratch {
    size: (u32, u32),
    format: DXGI_FORMAT,
    texture: ID3D11Texture2D,
    target: ID3D11RenderTargetView,
    view: ID3D11ShaderResourceView,
}

struct Pipeline {
    vertex: ID3D11VertexShader,
    downscale: ID3D11PixelShader,
    blur: ID3D11PixelShader,
    composite: ID3D11PixelShader,
    sampler: ID3D11SamplerState,
    blend: ID3D11BlendState,
    params: ID3D11Buffer,
}

/// The shaders and scratch textures, made on the first blur of a device.
#[derive(Default)]
pub(crate) struct BackdropBlur {
    device: Option<ID3D11Device>,
    pipeline: Option<Pipeline>,
    scratch: Vec<Scratch>,
    /// Set when the shaders failed to build: blurs draw their tint only.
    failed: bool,
}

/// Whether `scene` itself paints a backdrop blur; nested scenes (layer tiles,
/// rounded clip content) paint their tint as a quad (`paint_backdrop_blur`).
pub(crate) fn has_backdrop_blur(scene: &Scene) -> bool {
    scene.polychrome_sprites.iter().any(|sprite| backdrop_blur_radius(sprite).is_some())
}

/// Whether a polychrome batch of `texture` holds backdrop blurs.
pub(crate) fn is_backdrop_texture(texture: gpui::AtlasTextureId) -> bool {
    texture.index == gpui::BACKDROP_TEXTURE_INDEX
}

fn compile(source: &str, entry: PCSTR, profile: PCSTR) -> Result<ID3DBlob> {
    let mut code = None;
    let mut errors = None;
    // SAFETY: the source outlives the call; the blobs are written once.
    let result = unsafe {
        D3DCompile(
            source.as_ptr() as *const c_void,
            source.len(),
            s!("backdrop_blur.hlsl"),
            None,
            None,
            entry,
            profile,
            D3DCOMPILE_OPTIMIZATION_LEVEL3,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    if let Err(error) = result {
        let message = errors
            .map(|blob: ID3DBlob| {
                // SAFETY: the error blob holds the compiler's message bytes.
                let bytes = unsafe { slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize()) };
                String::from_utf8_lossy(bytes).into_owned()
            })
            .unwrap_or_default();
        anyhow::bail!("compiling the backdrop blur shaders: {error} {message}");
    }
    code.context("backdrop blur shader blob")
}

fn blob_bytes(blob: &ID3DBlob) -> &[u8] {
    // SAFETY: the blob owns its bytes for as long as it lives.
    unsafe { slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize()) }
}

impl Pipeline {
    fn new(device: &ID3D11Device) -> Result<Self> {
        let vertex_blob = compile(SHADER, s!("blur_vertex"), s!("vs_4_0"))?;
        let pixel = |entry: PCSTR| -> Result<ID3D11PixelShader> {
            let blob = compile(SHADER, entry, s!("ps_4_0"))?;
            let mut shader = None;
            // SAFETY: the bytes are a compiled ps_4_0 shader.
            unsafe { device.CreatePixelShader(blob_bytes(&blob), None, Some(&mut shader))? };
            shader.context("pixel shader")
        };
        let mut vertex = None;
        // SAFETY: the bytes are a compiled vs_4_0 shader.
        unsafe { device.CreateVertexShader(blob_bytes(&vertex_blob), None, Some(&mut vertex))? };
        let sampler_desc = D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            MaxLOD: f32::MAX,
            ..Default::default()
        };
        let mut sampler = None;
        // SAFETY: a plain sampler description.
        unsafe { device.CreateSamplerState(&sampler_desc, Some(&mut sampler))? };
        let mut blend_desc = D3D11_BLEND_DESC::default();
        blend_desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            SrcBlend: D3D11_BLEND_ONE,
            DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D11_BLEND_OP_ADD,
            SrcBlendAlpha: D3D11_BLEND_ONE,
            DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOpAlpha: D3D11_BLEND_OP_ADD,
            RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
        };
        let mut blend = None;
        // SAFETY: a premultiplied alpha blend description.
        unsafe { device.CreateBlendState(&blend_desc, Some(&mut blend))? };
        let buffer_desc = D3D11_BUFFER_DESC {
            ByteWidth: mem::size_of::<Params>() as u32,
            Usage: D3D11_USAGE_DYNAMIC,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
            ..Default::default()
        };
        let mut params = None;
        // SAFETY: a dynamic constant buffer the size of `Params`, a multiple of 16 bytes.
        unsafe { device.CreateBuffer(&buffer_desc, None, Some(&mut params))? };
        Ok(Self {
            vertex: vertex.context("vertex shader")?,
            downscale: pixel(s!("downscale_fragment"))?,
            blur: pixel(s!("blur_fragment"))?,
            composite: pixel(s!("composite_fragment"))?,
            sampler: sampler.context("sampler")?,
            blend: blend.context("blend state")?,
            params: params.context("params buffer")?,
        })
    }
}

impl BackdropBlur {
    fn for_device(&mut self, device: &ID3D11Device) {
        if self.device.as_ref() != Some(device) {
            *self = Self { device: Some(device.clone()), ..Default::default() };
        }
    }

    /// A scratch texture of `size` and `format`, not one of `taken`.
    fn scratch(&mut self, device: &ID3D11Device, size: (u32, u32), format: DXGI_FORMAT, taken: &[usize]) -> Result<usize> {
        if let Some(index) = (0..self.scratch.len()).find(|index| !taken.contains(index) && self.scratch[*index].size == size && self.scratch[*index].format == format) {
            return Ok(index);
        }
        if self.scratch.len() >= MAX_CACHED_TEXTURES
            && let Some(index) = (0..self.scratch.len()).find(|index| !taken.contains(index))
        {
            self.scratch.remove(index);
        }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size.0.max(1),
            Height: size.1.max(1),
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            ..Default::default()
        };
        let (mut texture, mut target, mut view) = (None, None, None);
        // SAFETY: a render target texture of the target's format, at most the window's size.
        unsafe {
            device.CreateTexture2D(&desc, None, Some(&mut texture))?;
            let texture = texture.as_ref().context("scratch texture")?;
            device.CreateRenderTargetView(texture, None, Some(&mut target))?;
            device.CreateShaderResourceView(texture, None, Some(&mut view))?;
        }
        self.scratch.push(Scratch {
            size,
            format,
            texture: texture.context("scratch texture")?,
            target: target.context("scratch target view")?,
            view: view.context("scratch view")?,
        });
        Ok(self.scratch.len() - 1)
    }
}

/// Draws the backdrop blurs `range` of `sprites` into the render target bound
/// on `context`, which then stays bound (without a depth buffer).
pub(crate) fn draw(
    blur: &mut BackdropBlur,
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    sprites: &[PolychromeSprite],
    range: std::ops::Range<usize>,
) -> Result<()> {
    blur.for_device(device);
    if blur.failed {
        return Ok(());
    }
    if blur.pipeline.is_none() {
        match Pipeline::new(device) {
            Ok(pipeline) => blur.pipeline = Some(pipeline),
            Err(error) => {
                blur.failed = true;
                log::error!("{error:#}");
                return Ok(());
            }
        }
    }
    let mut targets = [None];
    let mut viewport = [D3D11_VIEWPORT::default()];
    let mut viewports = 1;
    // SAFETY: reads the bound render target and viewport into arrays of one.
    unsafe {
        context.OMGetRenderTargets(Some(&mut targets), None);
        context.RSGetViewports(&mut viewports, Some(viewport.as_mut_ptr()));
    }
    let Some(target_view) = targets[0].clone() else { return Ok(()) };
    // SAFETY: the view of a live render target.
    let resource: ID3D11Resource = unsafe { target_view.GetResource()? };
    let target_texture: ID3D11Texture2D = resource.cast()?;
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: the description of a live texture.
    unsafe { target_texture.GetDesc(&mut desc) };
    let (width, height) = (desc.Width as i64, desc.Height as i64);
    let result = (|| -> Result<()> {
        for sprite in &sprites[range] {
            let Some(radius) = backdrop_blur_radius(sprite) else { continue };
            draw_one(blur, device, context, sprite, radius, &target_view, &target_texture, desc.Format, (width, height))?;
        }
        Ok(())
    })();
    // SAFETY: rebinds the frame's render target and viewport; the frame of a blur draws without a depth buffer.
    unsafe {
        context.OMSetRenderTargets(Some(&[Some(target_view)]), None);
        context.RSSetViewports(Some(&viewport));
    }
    result
}

#[allow(clippy::too_many_arguments, reason = "the device objects, the sprite and the render target")]
fn draw_one(
    blur: &mut BackdropBlur,
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    sprite: &PolychromeSprite,
    radius: f32,
    target_view: &ID3D11RenderTargetView,
    target_texture: &ID3D11Texture2D,
    format: DXGI_FORMAT,
    (width, height): (i64, i64),
) -> Result<()> {
    let bounds = sprite.bounds;
    let (left, top) = (bounds.origin.x.0.floor() as i64, bounds.origin.y.0.floor() as i64);
    let (right, bottom) = ((bounds.origin.x.0 + bounds.size.width.0).ceil() as i64, (bounds.origin.y.0 + bounds.size.height.0).ceil() as i64);
    if right <= left || bottom <= top || right <= 0 || bottom <= 0 || left >= width || top >= height {
        return Ok(());
    }
    let sigma = radius.max(1.0);
    let mut levels = 0;
    while sigma / (1u32 << levels) as f32 > MAX_SIGMA && levels < MAX_LEVELS {
        levels += 1;
    }
    let level_sigma = sigma / (1u32 << levels) as f32;
    // The gaussian reaches about 3 sigma: the copy holds that much around the element.
    let padding = (sigma * 3.0).ceil() as i64 + 2;
    let region = [(left - padding).max(0), (top - padding).max(0), (right + padding).min(width), (bottom + padding).min(height)];
    let size = ((region[2] - region[0]) as u32, (region[3] - region[1]) as u32);
    if size.0 == 0 || size.1 == 0 {
        return Ok(());
    }

    let mut taken = Vec::new();
    let copy = blur.scratch(device, size, format, &taken)?;
    taken.push(copy);
    let source_box = D3D11_BOX { left: region[0] as u32, top: region[1] as u32, front: 0, right: region[2] as u32, bottom: region[3] as u32, back: 1 };
    // SAFETY: both textures are live, of one format, and the box lies inside the render target.
    unsafe {
        context.OMSetRenderTargets(None, None);
        context.CopySubresourceRegion(&blur.scratch[copy].texture, 0, 0, 0, 0, target_texture, 0, Some(&source_box));
    }

    let pipeline = blur.pipeline.as_ref().context("backdrop blur pipeline")?;
    let (vertex, downscale_shader, blur_shader, composite_shader, sampler, blend, params) = (
        pipeline.vertex.clone(),
        pipeline.downscale.clone(),
        pipeline.blur.clone(),
        pipeline.composite.clone(),
        pipeline.sampler.clone(),
        pipeline.blend.clone(),
        pipeline.params.clone(),
    );
    // SAFETY: binds this module's shaders, sampler and constant buffer; the frame forgets its bindings after.
    unsafe {
        context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
        context.VSSetShader(&vertex, None);
        context.PSSetSamplers(0, Some(&[Some(sampler)]));
        context.VSSetConstantBuffers(3, Some(&[Some(params.clone())]));
        context.PSSetConstantBuffers(3, Some(&[Some(params.clone())]));
        context.OMSetDepthStencilState(None, 0);
    }
    let write = |values: Params| -> Result<()> {
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: a dynamic constant buffer of `Params`' size, written whole and unmapped.
        unsafe {
            context.Map(&params, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))?;
            std::ptr::copy_nonoverlapping(&values as *const Params as *const u8, mapped.pData as *mut u8, mem::size_of::<Params>());
            context.Unmap(&params, 0);
        }
        Ok(())
    };
    // A full screen pass from `source` into `destination`, both scratch textures.
    let pass = |shader: &ID3D11PixelShader, source: &ID3D11ShaderResourceView, destination: &ID3D11RenderTargetView, size: (u32, u32), values: Params| -> Result<()> {
        write(Params { dest: [0., 0., size.0 as f32, size.1 as f32], source: [0., 0., 1., 1.], target: [size.0 as f32, size.1 as f32, values.target[2], values.target[3]], ..values })?;
        let viewport = D3D11_VIEWPORT { TopLeftX: 0., TopLeftY: 0., Width: size.0 as f32, Height: size.1 as f32, MinDepth: 0., MaxDepth: 1. };
        // SAFETY: the destination is a render target the source is not; the shaders read slot 0.
        unsafe {
            context.PSSetShaderResources(0, Some(&[None]));
            context.OMSetRenderTargets(Some(&[Some(destination.clone())]), None);
            context.RSSetViewports(Some(&[viewport]));
            context.OMSetBlendState(None, None, 0xffff_ffff);
            context.PSSetShader(shader, None);
            context.PSSetShaderResources(0, Some(&[Some(source.clone())]));
            context.Draw(4, 0);
        }
        Ok(())
    };

    // Halve the copy `levels` times.
    let mut current = copy;
    let mut current_size = size;
    for _ in 0..levels {
        let next_size = (current_size.0.div_ceil(2).max(1), current_size.1.div_ceil(2).max(1));
        let next = blur.scratch(device, next_size, format, &taken)?;
        taken.push(next);
        pass(&downscale_shader, &blur.scratch[current].view, &blur.scratch[next].target, next_size, Params::default())?;
        current = next;
        current_size = next_size;
    }
    // The separable gaussian: across into a scratch, then down back.
    let across = blur.scratch(device, current_size, format, &taken)?;
    taken.push(across);
    let texel = [1. / current_size.0 as f32, 1. / current_size.1 as f32];
    let taps = (level_sigma * 3.0).ceil().clamp(1., 16.);
    let blur_params = |direction: [f32; 2]| Params { step: [texel[0], texel[1], direction[0], direction[1]], target: [0., 0., level_sigma, taps], ..Default::default() };
    pass(&blur_shader, &blur.scratch[current].view, &blur.scratch[across].target, current_size, blur_params([1., 0.]))?;
    pass(&blur_shader, &blur.scratch[across].view, &blur.scratch[current].target, current_size, blur_params([0., 1.]))?;

    // Back into the render target over the element, under its tint.
    let tint: Rgba = backdrop_tint(sprite).into();
    let mask = sprite.content_mask.bounds;
    let radii = sprite.corner_radii;
    let (region_width, region_height) = (size.0 as f32, size.1 as f32);
    let element = [bounds.origin.x.0, bounds.origin.y.0, bounds.size.width.0, bounds.size.height.0];
    write(Params {
        dest: element,
        source: [(element[0] - region[0] as f32) / region_width, (element[1] - region[1] as f32) / region_height, element[2] / region_width, element[3] / region_height],
        tint: [tint.r, tint.g, tint.b, tint.a],
        radii: [radii.top_left.0, radii.top_right.0, radii.bottom_right.0, radii.bottom_left.0],
        bounds: element,
        clip: [mask.origin.x.0, mask.origin.y.0, mask.origin.x.0 + mask.size.width.0, mask.origin.y.0 + mask.size.height.0],
        target: [width as f32, height as f32, 0., 0.],
        ..Default::default()
    })?;
    let viewport = D3D11_VIEWPORT { TopLeftX: 0., TopLeftY: 0., Width: width as f32, Height: height as f32, MinDepth: 0., MaxDepth: 1. };
    // SAFETY: the render target is no shader resource here; the blurred scratch is.
    unsafe {
        context.OMSetRenderTargets(Some(&[Some(target_view.clone())]), None);
        context.RSSetViewports(Some(&[viewport]));
        context.OMSetBlendState(&blend, None, 0xffff_ffff);
        context.PSSetShader(&composite_shader, None);
        context.PSSetShaderResources(0, Some(&[Some(blur.scratch[current].view.clone())]));
        context.Draw(4, 0);
        context.PSSetShaderResources(0, Some(&[None]));
    }
    Ok(())
}
