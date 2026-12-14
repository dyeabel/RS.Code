//! The product icon theme (productIconThemeData.ts): an extension's `productIconThemes` contribution maps icon ids
//! to glyphs of its icon fonts. GPUI's text system cannot load icon fonts (no 'm' glyph), so each glyph is read with
//! ttf-parser and drawn as an SVG path, sized and placed as the `.codicon` glyph of `font-size` and `line-height: 1`.

use std::collections::HashMap;

use anyhow::Context as _;
use exthost::scan::ScannedExtension;
use serde_json::Value;

use crate::file_icons::{font_character, glyph_outline};

/// `ThemeSettingDefaults.PRODUCT_ICON_THEME`: the codicons, no contributed theme.
pub const DEFAULT_PRODUCT_ICON_THEME: &str = "Default";

/// A `contributes.productIconThemes` entry: its settings id, label and description.
pub struct ProductIconThemeEntry {
    pub settings_id: String,
    pub label: String,
    pub description: Option<String>,
}

/// `contributes.productIconThemes` of every extension; an entry without an id or a path is skipped.
pub fn product_icon_themes(extensions: &[ScannedExtension]) -> Vec<ProductIconThemeEntry> {
    let mut entries = Vec::new();
    for extension in extensions {
        for theme in extension.description["contributes"]["productIconThemes"].as_array().into_iter().flatten() {
            let (Some(id), Some(path)) = (theme["id"].as_str(), theme["path"].as_str()) else { continue };
            let label = theme["label"].as_str().map_or_else(|| path.rsplit('/').next().unwrap_or(path).to_string(), str::to_string);
            entries.push(ProductIconThemeEntry { settings_id: id.to_string(), label, description: theme["description"].as_str().map(str::to_owned) });
        }
    }
    entries
}

struct Glyph {
    outline: String,
    units_per_em: f32,
    ascender: f32,
    descender: f32,
    advance: f32,
}

pub struct ProductIconTheme {
    /// The theme's id in `contributes.productIconThemes`, its `workbench.productIconTheme` value.
    pub settings_id: String,
    glyphs: HashMap<String, Glyph>,
}

impl ProductIconTheme {
    /// `_loadProductIconThemeDocument`: the fonts with a valid id and source, then each icon definition whose font
    /// (its `fontId`, else the first font) loaded and has the glyph. Invalid parts are skipped as upstream warns.
    pub fn load(extensions: &[ScannedExtension], settings_id: &str) -> anyhow::Result<Self> {
        let (extension, path) = extensions
            .iter()
            .find_map(|extension| {
                let themes = extension.description["contributes"]["productIconThemes"].as_array()?;
                let theme = themes.iter().find(|theme| theme["id"] == settings_id)?;
                Some((extension, theme["path"].as_str()?))
            })
            .with_context(|| format!("no product icon theme {settings_id}"))?;
        let document_path = extension.location.join(path);
        let document: Value = serde_json::from_str(&crate::theme::strip_jsonc(&std::fs::read_to_string(&document_path)?))?;
        let folder = document_path.parent().expect("a theme file has a folder");
        let fonts = document["fonts"].as_array().context("product icon theme without fonts")?;
        let primary_font_id = fonts.first().and_then(|font| font["id"].as_str()).context("product icon theme without fonts")?;
        let mut faces: HashMap<&str, Vec<u8>> = HashMap::new();
        for font in fonts {
            let Some(id) = font["id"].as_str().filter(|id| is_font_id(id)) else { continue };
            // The first source the font loads from, as the browser's @font-face falls back through `src`.
            let data = font["src"].as_array().into_iter().flatten().find_map(|source| {
                let data = std::fs::read(folder.join(source["path"].as_str()?)).ok()?;
                match source["format"].as_str()? {
                    "woff" => wuff::decompress_woff1(&data).ok(),
                    "woff2" => wuff::decompress_woff2(&data).ok(),
                    "truetype" | "opentype" => Some(data),
                    _ => None,
                }
            });
            if let Some(data) = data {
                faces.insert(id, data);
            }
        }
        let faces: HashMap<&str, ttf_parser::Face> = faces.iter().filter_map(|(id, data)| Some((*id, ttf_parser::Face::parse(data, 0).ok()?))).collect();
        let mut glyphs = HashMap::new();
        for (icon_id, definition) in document["iconDefinitions"].as_object().into_iter().flatten() {
            let Some(character) = definition["fontCharacter"].as_str().and_then(font_character) else { continue };
            let font_id = definition["fontId"].as_str().unwrap_or(primary_font_id);
            let Some(face) = faces.get(font_id) else { continue };
            let Some(glyph) = Glyph::of(face, character) else { continue };
            glyphs.insert(icon_id.clone(), glyph);
        }
        Ok(ProductIconTheme { settings_id: settings_id.to_string(), glyphs })
    }

    /// The SVG of the first of `ids` the theme defines (`_resolveIconDefinition`: an icon, then its defaults) in a
    /// `size` square, as the glyph sits in a `.codicon` box of `font-size: size` and `line-height: 1`: centered on its
    /// advance, the baseline where the half-leading puts it. `None` when the theme defines none.
    pub fn svg(&self, ids: &[&str], size: f32) -> Option<String> {
        ids.iter().find_map(|id| self.glyphs.get(*id)).map(|glyph| glyph.svg(size))
    }
}

impl Glyph {
    /// The glyph in a `size` square as it sits in a `.codicon` box of `font-size: size` and `line-height: 1`: centered
    /// on its advance, the baseline where the half-leading puts it.
    fn svg(&self, size: f32) -> String {
        let scale = size / self.units_per_em;
        let x = (size - self.advance * scale) / 2.;
        let baseline = (size - (self.ascender - self.descender) * scale) / 2. + self.ascender * scale;
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 {size} {size}"><path transform="translate({x} {baseline}) scale({scale} -{scale})" d="{}"/></svg>"#,
            self.outline
        )
    }

    fn of(face: &ttf_parser::Face, character: char) -> Option<Self> {
        let (outline, units_per_em) = glyph_outline(face, character)?;
        let advance = face.glyph_index(character).and_then(|glyph| face.glyph_hor_advance(glyph)).map_or(units_per_em, f32::from);
        Some(Glyph { outline, units_per_em, ascender: f32::from(face.ascender()), descender: f32::from(face.descender()), advance })
    }
}

/// A `contributes.icons` entry (iconExtensionPoint.ts): a glyph of the extension's icon font, or another icon's id.
enum ContributedIcon {
    Glyph(Glyph),
    Default(String),
}

/// The icons extensions register in the icon registry (iconExtensionPoint.ts `IconExtensionPoint`), which theme icons
/// such as `$(gitlens-gitlens)` of a view container name.
#[derive(Default)]
pub struct ContributedIcons {
    icons: HashMap<String, ContributedIcon>,
}

impl ContributedIcons {
    /// Every extension's `contributes.icons`: an entry with an invalid id or default, or whose font does not load or
    /// lacks the character, is skipped as upstream reports it.
    pub fn new(extensions: &[ScannedExtension]) -> Self {
        let mut icons = HashMap::new();
        for extension in extensions {
            let Some(entries) = extension.description["contributes"]["icons"].as_object() else { continue };
            let mut fonts: HashMap<String, Option<Vec<u8>>> = HashMap::new();
            for (id, entry) in entries {
                let default = &entry["default"];
                if let Some(default) = default.as_str() {
                    icons.insert(id.clone(), ContributedIcon::Default(default.to_string()));
                    continue;
                }
                let (Some(font_path), Some(character)) = (default["fontPath"].as_str(), default["fontCharacter"].as_str().and_then(font_character)) else { continue };
                let data = fonts.entry(font_path.to_string()).or_insert_with(|| {
                    let data = std::fs::read(extension.location.join(font_path)).ok()?;
                    match font_path.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).as_deref() {
                        Some("woff") => wuff::decompress_woff1(&data).ok(),
                        Some("woff2") => wuff::decompress_woff2(&data).ok(),
                        Some("ttf") => Some(data),
                        _ => None,
                    }
                });
                let Some(face) = data.as_deref().and_then(|data| ttf_parser::Face::parse(data, 0).ok()) else { continue };
                if let Some(glyph) = Glyph::of(&face, character) {
                    icons.insert(id.clone(), ContributedIcon::Glyph(glyph));
                }
            }
        }
        ContributedIcons { icons }
    }

    /// The SVG of contributed icon `id` in a `size` square, following its `default` references; `Err` with the id
    /// the references end at when that is no contributed icon (a codicon, or `id` itself).
    pub fn resolve<'a>(&'a self, mut id: &'a str, size: f32) -> Result<String, &'a str> {
        // A cycle of defaults ends here as an unknown icon.
        for _ in 0..16 {
            match self.icons.get(id) {
                Some(ContributedIcon::Glyph(glyph)) => return Ok(glyph.svg(size)),
                Some(ContributedIcon::Default(default)) => id = default,
                None => break,
            }
        }
        Err(id)
    }
}

/// `restoreProductIconTheme`: the theme `workbench.productIconTheme` names, `None` for Default or a theme that is not
/// installed or does not load.
pub fn settings_product_icons(extensions: &[ScannedExtension], settings: &config::service::Settings) -> Option<ProductIconTheme> {
    let id = settings.get_value(Some("workbench.productIconTheme"), &Default::default())?;
    let id = id.as_str().filter(|id| *id != DEFAULT_PRODUCT_ICON_THEME)?;
    match ProductIconTheme::load(extensions, id) {
        Ok(theme) => Some(theme),
        Err(error) => {
            eprintln!("loading product icon theme {id}: {error:#}");
            None
        }
    }
}

/// iconRegistry.ts `fontIdRegex`.
fn is_font_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fixture_theme_draws_its_glyphs_for_codicon_ids() {
        let fixture = exthost::scan::scan_extension(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../port/fixtures/extensions/product-icons"), false).unwrap();
        let extensions = [fixture];
        assert_eq!(product_icon_themes(&extensions).iter().map(|theme| theme.label.as_str()).collect::<Vec<_>>(), ["Fixture Icons"]);
        let theme = ProductIconTheme::load(&extensions, "fixture-icons").unwrap();
        let files = theme.svg(&["files"], 16.).unwrap();
        assert!(files.starts_with(r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16""#));
        assert!(files.contains(r#"d="M"#));
        assert_ne!(files, theme.svg(&["search"], 16.).unwrap());
        assert!(theme.svg(&["gear"], 16.).is_none());
        let explorer = theme.svg(&crate::codicons::icon_ids("explorer-view-icon"), 16.).unwrap();
        assert_ne!(explorer, files);
        assert_eq!(theme.svg(&crate::codicons::icon_ids("open-editors-view-icon"), 16.), None);
        assert_eq!(theme.svg(&crate::codicons::icon_ids("search-view-icon"), 16.), None);
        assert_eq!(theme.svg(&crate::codicons::icon_ids("run-view-icon"), 16.), theme.svg(&["debug-alt"], 16.));
    }

    #[test]
    fn contributed_icons_draw_their_font_glyph_or_end_at_their_default() {
        let location = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../port/fixtures/extensions/product-icons");
        let description = serde_json::json!({ "contributes": { "icons": {
            "port-files": { "description": "files", "default": { "fontPath": "codicon.woff2", "fontCharacter": "\\EB05" } },
            "port-alias": { "description": "alias", "default": "port-files" },
            "port-gear": { "description": "gear", "default": "gear" },
            "port-missing": { "description": "missing", "default": { "fontPath": "none.woff2", "fontCharacter": "\\EB05" } },
        } } });
        let icons = ContributedIcons::new(&[ScannedExtension { id: "port.icons".into(), location, description: description.into() }]);
        let files = icons.resolve("port-files", 16.).unwrap();
        assert!(files.contains(r#"d="M"#));
        assert_eq!(icons.resolve("port-alias", 16.), Ok(files));
        assert_eq!(icons.resolve("port-gear", 16.), Err("gear"));
        assert_eq!(icons.resolve("port-missing", 16.), Err("port-missing"));
        assert_eq!(icons.resolve("files", 16.), Err("files"));
    }
}
