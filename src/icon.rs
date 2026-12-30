//! Application icon decoded from the bundled PNG asset.

use eframe::egui;

const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

/// Return the RGBA window/taskbar icon. Falls back to a plain blue tile if the
/// embedded PNG ever fails to decode.
pub fn app_icon() -> egui::IconData {
    match image::load_from_memory(ICON_PNG) {
        Ok(decoded) => {
            let rgba = decoded.to_rgba8();
            let (width, height) = rgba.dimensions();
            egui::IconData {
                rgba: rgba.into_raw(),
                width,
                height,
            }
        }
        Err(_) => {
            let width = 32_u32;
            let height = 32_u32;
            egui::IconData {
                rgba: [64, 132, 224, 255].repeat((width * height) as usize),
                width,
                height,
            }
        }
    }
}

/// Return the bundled PNG bytes (256×256) for Linux desktop integration.
pub fn app_icon_png() -> &'static [u8] {
    ICON_PNG
}

/// Build an egui texture from the same icon so it can be drawn in the UI.
pub fn app_icon_texture(ctx: &egui::Context) -> egui::TextureHandle {
    let icon = app_icon();
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [icon.width as usize, icon.height as usize],
        &icon.rgba,
    );
    ctx.load_texture("app_icon", image, egui::TextureOptions::LINEAR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_is_square_rgba() {
        let icon = app_icon();
        assert_eq!(icon.width, icon.height);
        assert!(icon.width >= 64);
        assert_eq!(
            icon.rgba.len(),
            (icon.width as usize) * (icon.height as usize) * 4
        );
    }

    #[test]
    fn png_icon_is_256_square() {
        let decoded = image::load_from_memory(app_icon_png()).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (256, 256));
    }
}
