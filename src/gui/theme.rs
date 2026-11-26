//! Bundled GPUI Kit themes, frosted-glass material surfaces, and semantic palette.
use gpui_kit::App;
use gpui_kit::Global;
use gpui_kit::Hsla;
use gpui_kit::SharedString;
use gpui_kit::WindowBackgroundAppearance;
use gpui_kit::base::ScrollbarMode;
use gpui_kit::component::Theme;
use gpui_kit::component::ThemeColor;
use gpui_kit::component::ThemeRegistry;

pub const DEFAULT_THEME: &str = "MSI Monitor Ctrl";
#[cfg(test)]
const GLASS_TINT_ALPHA: f32 = 0.90;
const TEXT_CONTRAST: f32 = 4.5;
include!(concat!(env!("OUT_DIR"), "/bundled_themes.rs"));

#[derive(Clone, Copy)]
pub(super) struct WindowSurface {
  pub enabled: bool,
  pub supported: bool,
  pub opacity: f32,
}
impl Global for WindowSurface {}

/// Always derive materials from the selected theme, never a previous preview.
struct SolidPalette(ThemeColor);
impl Global for SolidPalette {}

#[cfg(target_os = "windows")]
pub fn glass_available() -> bool {
  use windows::Win32::System::Registry::HKEY_CURRENT_USER;
  use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
  use windows::Win32::System::Registry::RRF_RT_REG_DWORD;
  use windows::Win32::System::Registry::RRF_RT_REG_SZ;
  use windows::Win32::System::Registry::RegGetValueW;
  use windows::core::w;

  let mut build = [0u16; 32];
  let mut bytes = std::mem::size_of_val(&build) as u32;
  let status = unsafe {
    RegGetValueW(
      HKEY_LOCAL_MACHINE,
      w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
      w!("CurrentBuildNumber"),
      RRF_RT_REG_SZ,
      None,
      Some(build.as_mut_ptr().cast()),
      Some(&mut bytes),
    )
  };
  if status.is_err() {
    return false;
  }
  let end = build.iter().position(|c| *c == 0).unwrap_or(build.len());
  let build_num = String::from_utf16_lossy(&build[..end])
    .parse::<u32>()
    .unwrap_or(0);
  if build_num < 22000 {
    return false;
  }

  let mut transparency: u32 = 1;
  let mut tbytes = std::mem::size_of_val(&transparency) as u32;
  let tstatus = unsafe {
    RegGetValueW(
      HKEY_CURRENT_USER,
      w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
      w!("EnableTransparency"),
      RRF_RT_REG_DWORD,
      None,
      Some((&mut transparency as *mut u32).cast()),
      Some(&mut tbytes),
    )
  };
  tstatus.is_err() || transparency != 0
}

#[cfg(target_os = "macos")]
pub fn glass_available() -> bool {
  true
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn glass_available() -> bool {
  false
}

fn luminance(color: Hsla) -> f32 {
  let color = color.to_rgb();
  let linear = |channel: f32| {
    if channel <= 0.04045 {
      channel / 12.92
    } else {
      ((channel + 0.055) / 1.055).powf(2.4)
    }
  };
  0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

fn contrast(text: Hsla, background: Hsla) -> f32 {
  let text = luminance(background.blend(text));
  let background = luminance(background);
  (text.max(background) + 0.05) / (text.min(background) + 0.05)
}

fn readable_text(mut text: Hsla, foreground: Hsla, backgrounds: &[Hsla]) -> Hsla {
  text.a = 1.0;
  let minimum = |color| {
    backgrounds
      .iter()
      .map(|background| contrast(color, *background))
      .fold(f32::INFINITY, f32::min)
  };
  let target = TEXT_CONTRAST.min(minimum(foreground));
  if minimum(text) >= target {
    return text;
  }
  let original = text.to_rgb();
  for step in 1..=100 {
    text = original
      .blend(foreground.to_rgb().alpha(step as f32 / 100.0))
      .into();
    if minimum(text) >= target {
      break;
    }
  }
  text
}

fn material_colors(mut colors: ThemeColor, glass: bool, opacity: f32) -> ThemeColor {
  let tint = Hsla {
    a: if glass { opacity.clamp(0.5, 1.0) } else { 1.0 },
    ..colors.background
  };
  let wash = Hsla {
    a: 1.0,
    ..colors.foreground
  };
  let surface = |alpha| Hsla {
    a: alpha,
    ..wash
  };
  colors.background = if glass { surface(0.04) } else { tint };
  colors.group_box = surface(0.045);
  colors.muted = surface(0.05);
  colors.sidebar = surface(0.05);
  colors.title_bar = if glass {
    surface(0.025)
  } else {
    Hsla {
      a: 1.0,
      ..colors.title_bar
    }
  };
  colors.button = surface(0.06);
  colors.button_hover = surface(0.08);
  colors.button_active = surface(0.10);
  colors.button_secondary = surface(0.06);
  colors.button_secondary_hover = surface(0.08);
  colors.button_secondary_active = surface(0.10);
  colors.secondary = surface(0.06);
  colors.secondary_hover = surface(0.08);
  colors.secondary_active = surface(0.10);
  colors.switch = surface(0.14);
  if tint.l < 0.5 {
    colors.switch_thumb = wash;
  }
  colors.list = surface(0.025);
  colors.list_hover = surface(0.08);
  colors.list_active = surface(0.13);
  colors.list_head = surface(0.05);
  colors.border = surface(0.10);
  colors.input = surface(0.14);
  colors.sidebar_border = colors.border;
  colors.title_bar_border = colors.border;
  colors.popover.a = if glass { 0.96 } else { 1.0 };
  if glass {
    colors.button_primary.a = 0.88;
    colors.button_primary_hover.a = 0.94;
    colors.button_primary_active.a = 0.98;
  }
  let backgrounds: Vec<_> = [Hsla::black(), Hsla::white()]
    .into_iter()
    .flat_map(|backdrop| {
      let root = backdrop.blend(tint);
      let panel = root.blend(colors.muted);
      let card = panel.blend(colors.group_box);
      [
        root,
        panel,
        card,
        card.blend(colors.background),
        card.blend(colors.button_active),
      ]
    })
    .collect();
  let solid_background = Hsla {
    a: 1.0,
    ..tint
  }
  .blend(colors.muted)
  .blend(colors.group_box)
  .blend(colors.button_active);
  colors.foreground.a = 1.0;
  let foreground = colors.foreground;
  for text in [
    &mut colors.muted_foreground,
    &mut colors.group_box_foreground,
    &mut colors.sidebar_foreground,
    &mut colors.sidebar_accent_foreground,
    &mut colors.button_foreground,
    &mut colors.button_secondary_foreground,
    &mut colors.secondary_foreground,
    &mut colors.description_list_label_foreground,
  ] {
    *text = readable_text(*text, foreground, &[solid_background]);
    *text = readable_text(*text, foreground, &backgrounds);
  }
  colors
}

fn apply_material(cx: &mut App) {
  if let Some(solid) = cx.try_global::<SolidPalette>() {
    let colors = material_colors(
      solid.0,
      glass_active(cx),
      cx.global::<WindowSurface>().opacity,
    );
    Theme::update(cx, |theme| theme.colors = colors);
  }
}

pub fn init_glass(enabled: bool, opacity: u8, cx: &mut App) {
  cx.set_global(WindowSurface {
    enabled,
    supported: glass_available(),
    opacity: f32::from(opacity.clamp(50, 100)) / 100.0,
  });
}

pub fn glass_active(cx: &App) -> bool {
  cx.try_global::<WindowSurface>()
    .is_some_and(|surface| surface.enabled && surface.supported)
}

pub fn glass_supported(cx: &App) -> bool {
  cx.try_global::<WindowSurface>()
    .is_some_and(|surface| surface.supported)
}

pub fn background_appearance(cx: &App) -> WindowBackgroundAppearance {
  if glass_active(cx) {
    WindowBackgroundAppearance::Blurred
  } else {
    WindowBackgroundAppearance::Opaque
  }
}

pub fn set_glass(enabled: bool, cx: &mut App) {
  let mut surface = *cx.global::<WindowSurface>();
  if surface.enabled == enabled {
    return;
  }
  surface.enabled = enabled;
  cx.set_global(surface);
  apply_material(cx);
  let appearance = background_appearance(cx);
  cx.defer(move |cx| {
    for handle in cx.windows() {
      let _ = handle.update(cx, |_, window, _| {
        window.set_background_appearance(appearance)
      });
    }
    cx.refresh_windows();
  });
  cx.refresh_windows();
}

pub fn set_glass_opacity(opacity: u8, cx: &mut App) {
  let mut surface = *cx.global::<WindowSurface>();
  surface.opacity = f32::from(opacity.clamp(50, 100)) / 100.0;
  cx.set_global(surface);
  apply_material(cx);
  cx.refresh_windows();
}

/// Paint exactly once per window, above the native OS blur.
pub fn window_surface(cx: &App) -> Hsla {
  let mut tint = cx.global::<SolidPalette>().0.background;
  tint.a = if glass_active(cx) {
    cx.global::<WindowSurface>().opacity
  } else {
    1.0
  };
  tint
}

pub fn init(cx: &mut App) {
  for source in BUNDLED_THEMES {
    ThemeRegistry::global_mut(cx)
      .load_themes_from_str(source)
      .expect("bundled GPUI Kit theme must be valid");
  }
}

pub fn names(cx: &App) -> Vec<SharedString> {
  let mut names: Vec<_> = ThemeRegistry::global(cx).themes().keys().cloned().collect();
  names.sort_by_key(|name| name.to_lowercase());
  names.retain(|name| name.as_ref() != DEFAULT_THEME);
  names.insert(0, DEFAULT_THEME.into());
  names
}

pub fn apply(name: &str, cx: &mut App) -> SharedString {
  let name = if name == "Default" {
    DEFAULT_THEME
  } else {
    name
  };
  let config = ThemeRegistry::global(cx).themes().get(name).cloned();
  let selected = config
    .as_ref()
    .map(|config| config.name.clone())
    .unwrap_or_else(|| DEFAULT_THEME.into());
  let config = config
    .or_else(|| {
      ThemeRegistry::global(cx)
        .themes()
        .get(DEFAULT_THEME)
        .cloned()
    })
    .unwrap_or_else(|| ThemeRegistry::global(cx).default_dark_theme().clone());
  Theme::update(cx, |theme| {
    *theme = Theme::default();
    theme.apply_config(&config);
    theme.scrollbar_mode = ScrollbarMode::Always;
  });
  cx.set_global(SolidPalette(Theme::global(cx).colors));
  apply_material(cx);
  cx.refresh_windows();
  selected
}

#[allow(dead_code)]
#[derive(Clone, Copy)]
pub enum Palette {
  TitleBar,
  Panel,
  Card,
  Border,
  Input,
  Text,
  MutedText,
  Accent,
  Info,
  Warning,
}

impl Palette {
  pub fn color(self, cx: &App) -> Hsla {
    let colors = &Theme::global(cx).colors;
    match self {
      Self::TitleBar => colors.title_bar,
      Self::Panel => colors.muted,
      Self::Card => colors.group_box,
      Self::Border => colors.border,
      Self::Input => colors.background,
      Self::Text => colors.foreground,
      Self::MutedText => colors.muted_foreground,
      Self::Accent => colors.button_primary,
      Self::Info => colors.info,
      Self::Warning => colors.warning,
    }
  }
}

#[cfg(test)]
mod tests;
