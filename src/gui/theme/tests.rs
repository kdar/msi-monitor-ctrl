use super::*;

#[test]
fn glass_covers_surfaces_without_fading_content() {
  for solid in [*ThemeColor::dark(), *ThemeColor::light()] {
    let glass = material_colors(solid, true, GLASS_TINT_ALPHA);
    for surface in [
      glass.background,
      glass.group_box,
      glass.muted,
      glass.title_bar,
      glass.button,
      glass.button_secondary,
      glass.switch,
    ] {
      assert!(surface.a > 0.0 && surface.a < 1.0);
    }
    assert_eq!(glass.foreground.a, 1.0);
    assert_eq!(glass.muted_foreground.a, 1.0);
    assert_eq!(
      glass.button_primary_foreground,
      solid.button_primary_foreground
    );
    assert!(glass.button_hover.a > glass.button.a);
    assert!(glass.button_active.a > glass.button_hover.a);
    let opaque = material_colors(solid, false, GLASS_TINT_ALPHA);
    assert_eq!(opaque.background.a, 1.0);
    assert_eq!(opaque.title_bar.a, 1.0);
  }
}

#[test]
fn contrast_math_and_already_readable_colors_are_stable() {
  assert!((contrast(Hsla::white(), Hsla::black()) - 21.0).abs() < 0.001);
  assert_eq!(
    readable_text(Hsla::white(), Hsla::white(), &[Hsla::black()]),
    Hsla::white()
  );
  assert_eq!(
    readable_text(Hsla::black(), Hsla::black(), &[Hsla::white()]),
    Hsla::black()
  );
}

#[test]
fn every_bundled_theme_loads_and_preserves_contrast() {
  let mut registry = ThemeRegistry::default();
  for source in BUNDLED_THEMES {
    registry.load_themes_from_str(source).unwrap();
  }
  assert!(registry.themes().contains_key(DEFAULT_THEME));
  assert!(registry.themes().contains_key("Tokyo Night"));
  for config in registry.themes().values() {
    let mut theme = Theme::default();
    theme.apply_config(config);
    let source = theme.colors;
    for (glass, opacity) in [(false, 1.0), (true, 0.5), (true, 0.9), (true, 1.0)] {
      let colors = material_colors(source, glass, opacity);
      assert_eq!(
        colors.foreground,
        Hsla {
          a: 1.0,
          ..source.foreground
        },
        "Primary text changed in {}",
        config.name
      );
      if !glass {
        assert_eq!(colors.background.a, 1.0);
        assert_eq!(colors.title_bar.a, 1.0);
      }
    }
  }
}
