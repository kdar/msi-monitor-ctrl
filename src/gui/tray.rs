use std::sync::Arc;
use std::sync::mpsc;

use tray_icon::Icon;
use tray_icon::MouseButton;
use tray_icon::MouseButtonState;
use tray_icon::TrayIcon;
use tray_icon::TrayIconBuilder;
use tray_icon::TrayIconEvent;
use tray_icon::menu::Menu;
use tray_icon::menu::MenuEvent;
use tray_icon::menu::MenuId;
use tray_icon::menu::MenuItem;
use tray_icon::menu::PredefinedMenuItem;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
  ShowWindow,
  ReloadScript,
  TogglePause,
  Quit,
}

pub struct TrayController {
  _tray: TrayIcon,
  open_id: MenuId,
  reload_id: MenuId,
  pause_id: MenuId,
  quit_id: MenuId,
  rx: mpsc::Receiver<TrayAction>,
}

impl TrayController {
  pub fn new() -> Result<Self, String> {
    let menu = Menu::new();
    let open_item = MenuItem::new("Open MSI Monitor Ctrl", true, None);
    let reload_item = MenuItem::new("Reload Script", true, None);
    let pause_item = MenuItem::new("Pause / Resume Script", true, None);
    let quit_item = MenuItem::new("Quit", true, None);

    let open_id = open_item.id().clone();
    let reload_id = reload_item.id().clone();
    let pause_id = pause_item.id().clone();
    let quit_id = quit_item.id().clone();

    let _ = menu.append(&open_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&reload_item);
    let _ = menu.append(&pause_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&quit_item);

    let icon = load_tray_icon()?;
    let builder = TrayIconBuilder::new()
      .with_menu(Box::new(menu))
      .with_tooltip("MSI Monitor Ctrl");
    #[cfg(target_os = "macos")]
    let builder = builder.with_icon_templated(icon);
    #[cfg(not(target_os = "macos"))]
    let builder = builder.with_icon(icon);
    let tray = builder
      .build()
      .map_err(|e| format!("could not create tray icon: {e}"))?;

    let (tx, rx) = mpsc::channel();
    let tx_click = tx.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
      if matches!(
        event,
        TrayIconEvent::Click {
          button: MouseButton::Left,
          button_state: MouseButtonState::Up,
          ..
        } | TrayIconEvent::DoubleClick {
          button: MouseButton::Left,
          ..
        }
      ) {
        let _ = tx_click.send(TrayAction::ShowWindow);
      }
    }));

    let open_id_cb = open_id.clone();
    let reload_id_cb = reload_id.clone();
    let pause_id_cb = pause_id.clone();
    let quit_id_cb = quit_id.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
      let action = if event.id == open_id_cb {
        Some(TrayAction::ShowWindow)
      } else if event.id == reload_id_cb {
        Some(TrayAction::ReloadScript)
      } else if event.id == pause_id_cb {
        Some(TrayAction::TogglePause)
      } else if event.id == quit_id_cb {
        Some(TrayAction::Quit)
      } else {
        None
      };
      if let Some(action) = action {
        let _ = tx.send(action);
      }
    })));

    Ok(Self {
      _tray: tray,
      open_id,
      reload_id,
      pause_id,
      quit_id,
      rx,
    })
  }

  pub fn drain_actions(&self) -> Vec<TrayAction> {
    let _ = (&self.open_id, &self.reload_id, &self.pause_id, &self.quit_id);
    let mut actions = Vec::new();
    while let Ok(action) = self.rx.try_recv() {
      actions.push(action);
    }
    actions
  }
}

#[cfg(not(target_os = "macos"))]
const TRAY_ICON_PNG: &[u8] = include_bytes!("../../assets/msi-monitor-ctrl.png");

/// Load the app's tray icon:
/// - macOS: crisp 44x44 monochrome template silhouette matching `msi-monitor-ctrl.svg`
///   (macOS automatically tints it flat white in Dark Mode and flat black in Light Mode).
/// - Windows: embedded `.ico` resource, falling back to `msi-monitor-ctrl.png`.
/// - Linux: embedded `msi-monitor-ctrl.png`.
fn load_tray_icon() -> Result<Icon, String> {
  #[cfg(target_os = "macos")]
  {
    build_macos_template_icon()
  }
  #[cfg(not(target_os = "macos"))]
  {
    #[cfg(target_os = "windows")]
    if let Ok(icon) = Icon::from_resource(1, Some((32, 32))) {
      return Ok(icon);
    }
    load_embedded_png_icon().or_else(|_| build_monitor_icon())
  }
}

#[cfg(target_os = "macos")]
fn build_macos_template_icon() -> Result<Icon, String> {
  const SIZE: u32 = 44;
  let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];

  let in_rounded_rect = |x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32| -> bool {
    if x < x0 || x >= x1 || y < y0 || y >= y1 {
      return false;
    }
    let cx = if x < x0 + r {
      x0 + r
    } else if x > x1 - r {
      x1 - r
    } else {
      x
    };
    let cy = if y < y0 + r {
      y0 + r
    } else if y > y1 - r {
      y1 - r
    } else {
      y
    };
    let dx = x - cx;
    let dy = y - cy;
    dx * dx + dy * dy <= r * r
  };

  for py in 0..SIZE {
    for px in 0..SIZE {
      // 2x2 supersampling for crisp Retina anti-aliasing.
      let mut hits = 0u32;
      for sy in 0..2 {
        for sx in 0..2 {
          let x = px as f32 + (sx as f32 + 0.5) * 0.5;
          let y = py as f32 + (sy as f32 + 0.5) * 0.5;

          // Monitor bezel (hollow rounded rectangle)
          let outer_bezel = in_rounded_rect(x, y, 3.0, 5.0, 41.0, 31.0, 4.5);
          let inner_screen = in_rounded_rect(x, y, 6.5, 8.5, 37.5, 27.5, 2.0);
          let bezel = outer_bezel && !inner_screen;

          // Stand neck & rounded base
          let neck = (19.0..25.0).contains(&x) && (31.0..36.0).contains(&y);
          let base = in_rounded_rect(x, y, 12.0, 35.5, 32.0, 39.0, 1.75);

          // Left host card (solid) + Right host card (outlined) + center chevron '>'
          let left_card = in_rounded_rect(x, y, 9.5, 12.0, 17.5, 24.0, 2.0);
          let right_outer = in_rounded_rect(x, y, 26.5, 12.0, 34.5, 24.0, 2.0);
          let right_inner = in_rounded_rect(x, y, 28.5, 14.0, 32.5, 22.0, 0.8);
          let right_card = right_outer && !right_inner;

          // Switch chevron '>' centered at (22, 18)
          let dy = (y - 18.0).abs();
          let chevron = dy <= 3.5 && (x - (23.5 - dy)).abs() <= 1.15;

          if bezel || neck || base || left_card || right_card || chevron {
            hits += 1;
          }
        }
      }
      if hits > 0 {
        let alpha = ((hits * 255) / 4) as u8;
        let idx = ((py * SIZE + px) * 4) as usize;
        // Template images use alpha only; white RGB keeps them visible if rendered raw.
        rgba[idx] = 255;
        rgba[idx + 1] = 255;
        rgba[idx + 2] = 255;
        rgba[idx + 3] = alpha;
      }
    }
  }

  Icon::from_rgba(rgba, SIZE, SIZE).map_err(|e| format!("invalid macOS template icon: {e}"))
}

#[cfg(not(target_os = "macos"))]
fn load_embedded_png_icon() -> Result<Icon, String> {
  let img = image::load_from_memory_with_format(TRAY_ICON_PNG, image::ImageFormat::Png)
    .map_err(|e| format!("could not decode tray icon PNG: {e}"))?;
  let resized = img
    .resize_exact(32, 32, image::imageops::FilterType::Lanczos3)
    .into_rgba8();
  let (width, height) = resized.dimensions();
  Icon::from_rgba(resized.into_raw(), width, height)
    .map_err(|e| format!("invalid embedded tray icon: {e}"))
}

/// Crisp 32x32 amber-accented OLED monitor fallback icon.
#[cfg(not(target_os = "macos"))]
fn build_monitor_icon() -> Result<Icon, String> {
  const SIZE: u32 = 32;
  let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];

  let mut put = |x: u32, y: u32, r: u8, g: u8, b: u8, a: u8| {
    let idx = ((y * SIZE + x) * 4) as usize;
    rgba[idx] = r;
    rgba[idx + 1] = g;
    rgba[idx + 2] = b;
    rgba[idx + 3] = a;
  };

  for y in 0..SIZE {
    for x in 0..SIZE {
      // Monitor bezel: x in 2..30, y in 4..23
      let in_bezel = (2..30).contains(&x) && (4..23).contains(&y);
      let in_screen = (4..28).contains(&x) && (6..21).contains(&y);
      let in_neck = (13..19).contains(&x) && (23..27).contains(&y);
      let in_base = (9..23).contains(&x) && (27..29).contains(&y);

      if in_screen {
        // Dark screen with amber split-KVM accent bar
        if (15..17).contains(&x) && (8..19).contains(&y) {
          put(x, y, 245, 158, 11, 255);
        } else if (7..13).contains(&x) && (12..15).contains(&y) {
          put(x, y, 56, 189, 248, 255);
        } else if (19..25).contains(&x) && (12..15).contains(&y) {
          put(x, y, 245, 158, 11, 255);
        } else {
          put(x, y, 20, 24, 33, 255);
        }
      } else if in_bezel || in_neck || in_base {
        put(x, y, 226, 232, 240, 255);
      }
    }
  }

  Icon::from_rgba(rgba, SIZE, SIZE).map_err(|e| format!("invalid tray icon: {e}"))
}
