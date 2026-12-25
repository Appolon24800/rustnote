//! Material You schemes and the in-memory appearance preferences.

use material_colors::{color::Rgb, theme::ThemeBuilder};
use slint::{Color, ComponentHandle};

use crate::{
    platform::Services,
    ui::{App, Motion, Palette, Scheme},
};

/// Default and selectable palette seeds.
pub const SEEDS: [u32; 4] = [0x315A75, 0x006A60, 0x7955A6, 0xAA563F];

/// Appearance choices kept until the process exits.
#[derive(Default)]
pub struct Appearance {
    pub mode: usize,
    pub seed: Option<usize>,
    pub reduced: bool,
    pub system_reduced: bool,
}

impl Appearance {
    pub fn reduce_motion(&self) -> bool {
        self.reduced || self.system_reduced
    }
}

fn color(rgb: Rgb) -> Color {
    Color::from_rgb_u8(rgb.red, rgb.green, rgb.blue)
}

pub fn apply(ui: &App, services: &dyn Services, settings: &Appearance) {
    let accent = match settings.seed {
        Some(_) => None,
        None => services.accent_color_argb(),
    };
    let seed = settings
        .seed
        .map(|i| SEEDS[i])
        .or(accent)
        .unwrap_or(SEEDS[0]);
    let seed = Rgb::new((seed >> 16) as u8, (seed >> 8) as u8, seed as u8);
    let dark = match settings.mode {
        1 => false,
        2 => true,
        _ => services.is_dark_mode(),
    };
    let active = ui.global::<Scheme>();
    let seed_color = color(seed);
    ui.global::<Motion>().set_reduced(settings.reduce_motion());
    // The system can change its roles and keep the accent, so a scheme that
    // follows it is read again each time.
    if accent.is_none()
        && active.get_configured()
        && active.get_dark() == dark
        && active.get_seed() == seed_color
    {
        return;
    }
    let theme = ThemeBuilder::with_source(seed).build();
    let roles = if dark {
        theme.schemes.dark
    } else {
        theme.schemes.light
    };
    let palette = ui.global::<Palette>();
    macro_rules! apply_roles {
        ($($set:ident => $role:ident),* $(,)?) => {
            let system = accent
                .and_then(|_| services.system_colors(&[$(stringify!($role)),*], dark))
                .unwrap_or_default();
            let mut system = system.into_iter();
            $(palette.$set(system.next().flatten().map_or(color(roles.$role), subject_tint));)*
        };
    }
    apply_roles!(
        set_primary => primary, set_on_primary => on_primary,
        set_primary_container => primary_container, set_on_primary_container => on_primary_container,
        set_secondary => secondary, set_on_secondary => on_secondary,
        set_secondary_container => secondary_container, set_on_secondary_container => on_secondary_container,
        set_tertiary => tertiary, set_on_tertiary => on_tertiary,
        set_tertiary_container => tertiary_container, set_on_tertiary_container => on_tertiary_container,
        set_error => error, set_on_error => on_error,
        set_error_container => error_container, set_on_error_container => on_error_container,
        set_surface => surface, set_on_surface => on_surface, set_on_surface_variant => on_surface_variant,
        set_surface_dim => surface_dim, set_surface_bright => surface_bright,
        set_surface_container_lowest => surface_container_lowest, set_surface_container_low => surface_container_low,
        set_surface_container => surface_container, set_surface_container_high => surface_container_high,
        set_surface_container_highest => surface_container_highest, set_surface_variant => surface_variant,
        set_outline => outline, set_outline_variant => outline_variant, set_inverse_surface => inverse_surface,
        set_inverse_on_surface => inverse_on_surface, set_inverse_primary => inverse_primary, set_scrim => scrim,
    );
    active.set_dark(dark);
    active.set_seed(seed_color);
    active.set_configured(accent.is_none());
}

pub fn subject_tint(rgb: u32) -> Color {
    Color::from_rgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}
