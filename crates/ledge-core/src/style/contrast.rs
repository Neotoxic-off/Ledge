//! Every colour that Ledge draws can be read where it is drawn, in every style and accent.

use super::{Style, StyleSpec};
use crate::accent::Accent;
use crate::color::{Contrast, Rgba};
use crate::tokens;

/// The colour of a control or of the body under the pointer.
fn hovered(spec: &StyleSpec, ground: Rgba) -> Rgba {
    spec.text.with_alpha(tokens::HOVER_ALPHA).over(ground)
}

/// Everything that text and signs are drawn on.
fn grounds(spec: &StyleSpec) -> [Rgba; 4] {
    let (body, control) = (spec.body, spec.control().over(spec.body));
    [body, control, hovered(spec, body), hovered(spec, control)]
}

fn accents(spec: &StyleSpec) -> impl Iterator<Item = Rgba> {
    let scheme = spec.scheme;
    Accent::ALL.iter().map(move |accent| accent.color(scheme))
}

#[test]
fn every_text_is_readable_even_under_the_pointer() {
    for style in Style::ALL {
        let spec = style.spec();
        let texts = [spec.text, spec.text_secondary, spec.text_faint()];
        for ground in grounds(&spec) {
            for text in accents(&spec).chain(texts) {
                let contrast = text.contrast(ground);
                assert!(
                    contrast >= Contrast::READABLE,
                    "{style:?}: {text:?} on {ground:?} {contrast:?}"
                );
            }
        }
    }
}

#[test]
fn every_sign_is_visible_even_under_the_pointer() {
    for style in Style::ALL {
        let spec = style.spec();
        let states = spec.states;
        for ground in grounds(&spec) {
            for sign in [spec.edge(), states.danger, states.ok, states.warn] {
                let contrast = sign.contrast(ground);
                assert!(
                    contrast >= Contrast::VISIBLE,
                    "{style:?}: {sign:?} on {ground:?} {contrast:?}"
                );
            }
        }
    }
}

#[test]
fn the_reached_part_of_a_line_stands_out() {
    for style in Style::ALL {
        let spec = style.spec();
        for ground in [spec.body, spec.control().over(spec.body)] {
            let track = spec.track().over(ground);
            for accent in accents(&spec) {
                let contrast = accent.contrast(track);
                assert!(
                    contrast >= Contrast::VISIBLE,
                    "{style:?}: {accent:?} on {track:?} {contrast:?}"
                );
            }
        }
    }
}

#[test]
fn the_name_of_a_filled_button_is_readable() {
    for style in Style::ALL {
        let spec = style.spec();
        let ink = Accent::ink(spec.scheme);
        for fill in accents(&spec).chain([spec.states.danger]) {
            let at_rest = ink.contrast(fill);
            // The pointer lightens the name with its button.
            let pointed = hovered(&spec, ink).contrast(hovered(&spec, fill));
            assert!(
                at_rest >= Contrast::READABLE && pointed >= Contrast::READABLE,
                "{style:?}: {fill:?} {at_rest:?} {pointed:?}"
            );
        }
    }
}

#[test]
fn an_app_that_asks_for_attention_stays_readable() {
    for style in Style::ALL {
        let spec = style.spec();
        let warn = spec.states.warn;
        let at_rest = warn.with_alpha(tokens::ASKING_ALPHA).over(spec.body);
        for ground in [at_rest, hovered(&spec, at_rest)] {
            let (text, mark) = (spec.text.contrast(ground), warn.contrast(ground));
            assert!(
                text >= Contrast::READABLE && mark >= Contrast::VISIBLE,
                "{style:?}: {text:?} {mark:?}"
            );
        }
        // The mark in the badge has the colour of the body.
        let badge = spec.body.contrast(warn);
        assert!(badge >= Contrast::READABLE, "{style:?}: {badge:?}");
    }
}
