// hittir -- a launcher overlay for GTK4 Wayland shells
//
// SPDX-License-Identifier: MIT
// Copyright © Josep Bigorra <jjbigorra@gmail.com>

//! The panel's view of a [`LauncherStyle`].
//!
//! The widget module should not have to remember which geometry values are
//! clamped, how the placement arithmetic is called, how a saved style replaces
//! the view, or how the hint line is worded.  [`PanelConfig`] is the subset of a
//! style the panel draws with, already clamped; the derivation lives here so the
//! rules have one home and can be tested without a display.

use crate::launcher;
use crate::launcherkeys::LauncherKeys;
use crate::style::{Behaviour, CardAnchor, LauncherStyle};

/// The settings-dependent values one panel draws with.
///
/// The geometry and zoom fields are mutable: dragging the grip and the footer's
/// zoom buttons change the card without rewriting the settings file.  The
/// behaviour is adopted from the style on every save, and its limits, placement
/// and overrides are read through the methods below so this view never grows a
/// second copy of the schema.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PanelConfig {
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) icon_size: i32,
    pub(crate) font_scale: i32,
    behaviour: Behaviour,
}

impl PanelConfig {
    /// The values a style asks the panel to draw with, clamped to what the card
    /// can actually show.
    pub(crate) fn from_style(style: &LauncherStyle) -> Self {
        let settings = &style.behaviour.settings;

        Self {
            width: launcher::clamp_width(settings.width),
            height: launcher::clamp_height(settings.height),
            icon_size: launcher::clamp_icon_size(settings.icon_size),
            font_scale: launcher::clamp_font_scale(settings.font_scale),
            behaviour: style.behaviour.clone(),
        }
    }

    /// Adopt a saved style: replace every derived value and apply its prefix
    /// map to the live key map.  The caller repaints the footer from that map,
    /// so the hint and the keys can never disagree.
    pub(crate) fn adopt(&mut self, style: &LauncherStyle, keys: &mut LauncherKeys) {
        *self = Self::from_style(style);
        self.apply_prefixes(keys);
    }

    pub(crate) fn anchor(&self) -> CardAnchor {
        self.behaviour.anchor
    }

    pub(crate) fn margin(&self) -> i32 {
        self.behaviour.margin
    }

    pub(crate) fn result_limit(&self) -> usize {
        launcher::clamp_result_limit(self.behaviour.result_limit) as usize
    }

    pub(crate) fn app_limit(&self) -> usize {
        launcher::clamp_app_limit(self.behaviour.app_limit) as usize
    }

    /// The limit application mode uses: the empty entry browses applications,
    /// a typed query ranks matches.
    pub(crate) fn limit_for_query(&self, query: &str) -> usize {
        if query.is_empty() {
            self.app_limit()
        } else {
            self.result_limit()
        }
    }

    pub(crate) fn web_search(&self) -> Option<&String> {
        self.behaviour.web_search.as_ref()
    }

    pub(crate) fn terminal(&self) -> Option<&String> {
        self.behaviour.terminal.as_ref()
    }

    /// Where the layer surface goes when the widgets need more room than the
    /// configured minimum width or height.
    pub(crate) fn placement_for(
        &self,
        output_width: i32,
        output_height: i32,
        measured_width: i32,
        measured_height: i32,
    ) -> launcher::SurfacePlacement {
        launcher::surface_placement(
            output_width,
            output_height,
            self.width.max(measured_width),
            self.height.max(measured_height),
            self.anchor(),
            self.margin(),
        )
    }

    /// Apply this view's prefix map to the live key map.
    pub(crate) fn apply_prefixes(&self, keys: &mut LauncherKeys) {
        keys.apply_prefixes(self.behaviour.prefixes.as_deref());
    }
}

#[cfg(test)]
mod tests {
    use super::PanelConfig;
    use crate::launcher;
    use crate::launcherkeys::LauncherKeys;
    use crate::style::{Behaviour, CardAnchor, LauncherSettings, LauncherStyle};

    fn config_with(behaviour: Behaviour) -> PanelConfig {
        PanelConfig::from_style(&LauncherStyle {
            behaviour,
            ..LauncherStyle::default_style()
        })
    }

    #[test]
    fn the_default_view_is_the_default_card() {
        let config = PanelConfig::from_style(&LauncherStyle::default_style());

        assert_eq!(config.width, 660);
        assert_eq!(config.height, 640);
        assert_eq!(config.icon_size, 24);
        assert_eq!(config.font_scale, 100);
        assert_eq!(config.anchor(), CardAnchor::Top);
        assert_eq!(config.margin(), 120);
        assert_eq!(config.result_limit(), 40);
        assert_eq!(config.app_limit(), 600);
        assert_eq!(config.web_search(), None);
        assert_eq!(config.terminal(), None);
    }

    #[test]
    fn every_drawn_value_is_clamped_once() {
        let config = config_with(Behaviour {
            settings: LauncherSettings {
                width: 100,
                height: 9_000,
                icon_size: 2,
                font_scale: 300,
            },
            anchor: CardAnchor::Bottom,
            margin: 24,
            result_limit: 0,
            app_limit: 9_000,
            web_search: Some("https://example.test/?q=".to_owned()),
            terminal: Some("foot".to_owned()),
            prefixes: Some(vec![("window".to_owned(), "~".to_owned())]),
        });

        assert_eq!(config.width, 360);
        assert_eq!(config.height, 1200);
        assert_eq!(config.icon_size, 16);
        assert_eq!(config.font_scale, 200);
        assert_eq!(config.anchor(), CardAnchor::Bottom);
        assert_eq!(config.margin(), 24);
        assert_eq!(config.result_limit(), 1);
        assert_eq!(config.app_limit(), 5000);
        assert_eq!(
            config.web_search().map(String::as_str),
            Some("https://example.test/?q=")
        );
        assert_eq!(config.terminal().map(String::as_str), Some("foot"));
    }

    #[test]
    fn the_browse_and_query_limits_are_read_separately() {
        let config = config_with(Behaviour {
            result_limit: 3,
            app_limit: 9,
            ..Behaviour::default()
        });

        assert_eq!(config.limit_for_query(""), 9);
        assert_eq!(config.limit_for_query("a"), 3);
        assert_eq!(config.limit_for_query("firefox"), 3);
    }

    #[test]
    fn placement_is_the_same_arithmetic_as_the_card() {
        let config = PanelConfig::from_style(&LauncherStyle::default_style());

        assert_eq!(
            config.placement_for(1920, 1080, config.width, config.height),
            launcher::surface_placement(1920, 1080, 660, 640, CardAnchor::Top, 120)
        );
    }

    #[test]
    fn a_card_wider_than_its_setting_is_centred_at_its_real_width() {
        // The footer can impose a natural minimum (a 360px request measured
        // 421px on the live session).  The surface must use that width; using
        // the setting puts the card ~30px right of centre.
        let narrow = config_with(Behaviour {
            settings: LauncherSettings {
                width: 360,
                height: 300,
                ..LauncherSettings::default()
            },
            ..Behaviour::default()
        });
        let requested = narrow.placement_for(1880, 1253, 360, 300);
        let measured = narrow.placement_for(1880, 1253, 421, 300);

        assert_eq!(requested.width, 360);
        assert_eq!(measured.width, 421);
        assert_eq!(requested.left, (1880 - 360) / 2);
        assert_eq!(measured.left, (1880 - 421) / 2);
        assert!(measured.left < requested.left);
    }

    #[test]
    fn the_view_applies_its_prefixes_to_the_live_map() {
        let config = config_with(Behaviour {
            prefixes: Some(vec![
                ("run".to_owned(), ":".to_owned()),
                ("ssh".to_owned(), String::new()),
            ]),
            ..Behaviour::default()
        });
        let mut keys = LauncherKeys::new();

        config.apply_prefixes(&mut keys);

        assert_eq!(keys.prefix("run"), ":");
        assert_eq!(keys.prefix("ssh"), "");
        let hint = keys.hint();

        assert!(hint.contains(": run"), "{hint}");
        assert!(hint.contains("? web"), "{hint}");
        assert!(!hint.contains("% ssh"), "{hint}");
        assert!(hint.contains("Esc closes"), "{hint}");
    }

    #[test]
    fn a_map_with_no_prefixes_still_names_the_two_keys_that_always_work() {
        let disabled: Vec<(String, String)> = crate::launcherkeys::MODES
            .iter()
            .map(|mode| ((*mode).to_owned(), String::new()))
            .collect();
        let config = config_with(Behaviour {
            prefixes: Some(disabled),
            ..Behaviour::default()
        });
        let mut keys = LauncherKeys::new();

        config.apply_prefixes(&mut keys);

        assert_eq!(keys.hint(), "Tab completes   ·   Esc closes");
    }

    #[test]
    fn a_reload_replaces_geometry_placement_limits_and_prefixes() {
        let mut config = PanelConfig::from_style(&LauncherStyle::default_style());
        let mut keys = LauncherKeys::new();

        config.apply_prefixes(&mut keys);

        let saved = LauncherStyle {
            behaviour: Behaviour {
                settings: LauncherSettings {
                    width: 900,
                    height: 700,
                    icon_size: 48,
                    font_scale: 125,
                },
                anchor: CardAnchor::Bottom,
                margin: 7,
                result_limit: 12,
                app_limit: 34,
                web_search: Some("https://saved.test/?q=".to_owned()),
                terminal: Some("kitty".to_owned()),
                prefixes: Some(vec![("file".to_owned(), "!".to_owned())]),
            },
            ..LauncherStyle::default_style()
        };
        config.adopt(&saved, &mut keys);
        let hint = keys.hint();

        assert_eq!(config.width, 900);
        assert_eq!(config.height, 700);
        assert_eq!(config.icon_size, 48);
        assert_eq!(config.font_scale, 125);
        assert_eq!(config.anchor(), CardAnchor::Bottom);
        assert_eq!(config.margin(), 7);
        assert_eq!(config.result_limit(), 12);
        assert_eq!(config.app_limit(), 34);
        assert_eq!(
            config.web_search().map(String::as_str),
            Some("https://saved.test/?q=")
        );
        assert_eq!(config.terminal().map(String::as_str), Some("kitty"));
        assert_eq!(keys.prefix("file"), "!");
        assert!(hint.contains("! files"), "{hint}");
    }
}
