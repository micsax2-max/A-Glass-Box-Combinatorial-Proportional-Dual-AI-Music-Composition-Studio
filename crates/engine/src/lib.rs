pub mod arc;
pub mod counterpoint;
pub mod expand;
pub mod fragment;
pub mod glue;
pub mod realize;
pub mod solver;
pub mod theory;
pub mod variation;

pub use arc::{BarSlot, CompositionSpec, PieceTemplate, TensionCurve, TimeSignature};
pub use counterpoint::{create_counterpoint, CounterpointKind};
pub use expand::generate_motif_variations;
pub use fragment::{Fragment, FragmentId, FragmentLibrary, LibraryError, StylePack, TensionMetrics};
pub use realize::MidiNoteEvent;
pub use solver::{solve, SolvedBar, SolvedComposition, SolverConfig, SolverError};
pub use theory::{
    find_pivot_bridge, midi_to_name, Chord, ChordQuality, HarmonicFunction, Key, Mode, PivotBridge,
    PitchAnchor, PitchClass, RelativeNote, Tick, VoiceRole, PPQN,
};
pub use variation::{create_variation, VariationKind};

#[cfg(test)]
mod integration_tests {
    use super::*;

    #[test]
    fn golden_ratio_piece_solves_cleanly_without_voice_crossing() {
        let lib = FragmentLibrary::builtin_classical();
        let template = PieceTemplate::classical_8_bar(Key::new(PitchClass::C, Mode::Major));
        let cfg = SolverConfig::default();

        let comp = solve(&template, &lib, &cfg).expect("solver should succeed");
        let mel = &comp.tracks[&VoiceRole::Melody];
        let bas = &comp.tracks[&VoiceRole::Bass];

        assert_eq!(mel.len(), 8);
        assert_eq!(bas.len(), 8);

        // Verify Golden Ratio peak tension (bars 4-6) exceeds opening & closing tension
        let peak_tension = mel[4..=6]
            .iter()
            .map(|b| b.actual_tension)
            .fold(0.0f32, f32::max);
        assert!(
            peak_tension > mel[0].actual_tension,
            "expected climax tension ({peak_tension}) > opening ({})",
            mel[0].actual_tension
        );

        // Verify no voice crossing between Melody and Bass
        for (m, b) in mel.iter().zip(bas.iter()) {
            if let (Some(m_min), Some(b_max)) = (m.min_midi(), b.max_midi()) {
                assert!(
                    m_min >= b_max,
                    "voice crossing at bar {}: melody min {m_min} < bass max {b_max}",
                    m.bar_index
                );
            }
        }
    }

    #[test]
    fn locking_a_fragment_is_respected_by_solver() {
        let lib = FragmentLibrary::builtin_classical();
        let mut template = PieceTemplate::classical_8_bar(Key::new(PitchClass::G, Mode::Major));
        template.bars[0].lock(VoiceRole::Melody, "mel_tonic_calm_01");

        let comp = solve(&template, &lib, &SolverConfig::default()).expect("solver should succeed");
        assert_eq!(
            comp.tracks[&VoiceRole::Melody][0].fragment_id,
            "mel_tonic_calm_01"
        );
    }

    #[test]
    fn different_seeds_produce_varied_permutations() {
        let lib = FragmentLibrary::builtin_classical();
        let template = PieceTemplate::fibonacci_16_bar(Key::new(PitchClass::D, Mode::NaturalMinor));

        let c1 = solve(
            &template,
            &lib,
            &SolverConfig {
                seed: 1,
                temperature: 0.35,
                ..Default::default()
            },
        )
        .unwrap();
        let c2 = solve(
            &template,
            &lib,
            &SolverConfig {
                seed: 42,
                temperature: 0.35,
                ..Default::default()
            },
        )
        .unwrap();

        let ids1: Vec<_> = c1.tracks[&VoiceRole::Melody]
            .iter()
            .map(|b| &b.fragment_id)
            .collect();
        let ids2: Vec<_> = c2.tracks[&VoiceRole::Melody]
            .iter()
            .map(|b| &b.fragment_id)
            .collect();
        assert_ne!(ids1, ids2, "different seeds should roll different permutations");
    }

    #[test]
    fn all_builtin_styles_solve_cleanly_without_voice_crossing() {
        let cases = [
            (
                StylePack::Maestro,
                PieceTemplate::maestro_concert_16_bar(Key::new(PitchClass::C, Mode::NaturalMinor)),
            ),
            (
                StylePack::Fusion,
                PieceTemplate::fusion_16_bar(Key::new(PitchClass::D, Mode::Major)),
            ),
            (
                StylePack::Classical,
                PieceTemplate::classical_8_bar(Key::new(PitchClass::C, Mode::Major)),
            ),
            (
                StylePack::Bach,
                PieceTemplate::bach_invention_12_bar(Key::new(PitchClass::D, Mode::HarmonicMinor)),
            ),
            (
                StylePack::Beethoven,
                PieceTemplate::beethoven_symphonic_16_bar(Key::new(PitchClass::C, Mode::NaturalMinor)),
            ),
            (
                StylePack::Chopin,
                PieceTemplate::chopin_nocturne_16_bar(Key::new(PitchClass::Ds, Mode::Major)),
            ),
            (
                StylePack::Mendelssohn,
                PieceTemplate::mendelssohn_song_16_bar(Key::new(PitchClass::E, Mode::NaturalMinor)),
            ),
            (
                StylePack::Debussy,
                PieceTemplate::debussy_impression_16_bar(Key::new(PitchClass::Cs, Mode::Lydian)),
            ),
            (
                StylePack::Tchaikovsky,
                PieceTemplate::tchaikovsky_dance_16_bar(Key::new(PitchClass::D, Mode::Major)),
            ),
            (
                StylePack::Puccini,
                PieceTemplate::puccini_aria_16_bar(Key::new(PitchClass::G, Mode::Major)),
            ),
            (
                StylePack::Romantic,
                PieceTemplate::romantic_16_bar(Key::new(PitchClass::C, Mode::NaturalMinor)),
            ),
            (
                StylePack::Baroque,
                PieceTemplate::baroque_12_bar(Key::new(PitchClass::G, Mode::HarmonicMinor)),
            ),
            (
                StylePack::Jazz,
                PieceTemplate::jazz_12_bar(Key::new(PitchClass::F, Mode::Major)),
            ),
            (
                StylePack::Ambient,
                PieceTemplate::ambient_16_bar(Key::new(PitchClass::E, Mode::Lydian)),
            ),
        ];

        for (style, template) in cases {
            let lib = FragmentLibrary::for_style(style);
            let comp = solve(&template, &lib, &SolverConfig::default())
                .unwrap_or_else(|e| panic!("style {style:?} failed to solve: {e}"));
            let mel = &comp.tracks[&VoiceRole::Melody];
            let bas = &comp.tracks[&VoiceRole::Bass];
            assert_eq!(mel.len(), template.bars.len());
            for (m, b) in mel.iter().zip(bas.iter()) {
                if let (Some(m_min), Some(b_max)) = (m.min_midi(), b.max_midi()) {
                    assert!(
                        m_min >= b_max,
                        "style {style:?} voice crossing at bar {}: melody {m_min} < bass {b_max}",
                        m.bar_index
                    );
                }
            }
        }
    }

    #[test]
    fn custom_toml_composition_spec_loads_and_solves() {
        let toml_src = include_str!("../../../templates/example_custom.toml");
        let spec = CompositionSpec::from_toml_str(toml_src).expect("valid TOML spec");
        assert_eq!(spec.style, StylePack::Jazz);
        assert_eq!(spec.solver.seed, 2026);
        assert_eq!(spec.solver.beam_width, 24);
        assert_eq!(spec.template.bars.len(), 8);

        let lib = FragmentLibrary::for_style(spec.style);
        let comp = solve(&spec.template, &lib, &spec.solver).expect("custom spec solves");
        assert_eq!(comp.tracks[&VoiceRole::Melody].len(), 8);
    }

    #[test]
    fn expanded_style_libraries_have_order_of_magnitude_pool_size() {
        for style in [
            StylePack::Maestro,
            StylePack::Fusion,
            StylePack::Classical,
            StylePack::Bach,
            StylePack::Beethoven,
            StylePack::Chopin,
            StylePack::Mendelssohn,
            StylePack::Debussy,
            StylePack::Tchaikovsky,
            StylePack::Puccini,
            StylePack::Romantic,
            StylePack::Baroque,
            StylePack::Jazz,
            StylePack::Ambient,
        ] {
            let lib = FragmentLibrary::for_style(style);
            assert!(
                lib.fragments.len() >= 120,
                "style {style:?} expected >= 120 fragments, got {}",
                lib.fragments.len()
            );
        }

        let cls = FragmentLibrary::for_style(StylePack::Classical);
        let vars = generate_motif_variations(&cls.fragments[0]);
        assert_eq!(vars.len(), 4);
    }

    #[test]
    fn pivot_chord_modulation_shifts_key_and_solves_cleanly() {
        let c_maj = Key::new(PitchClass::C, Mode::Major);
        let g_maj = c_maj.dominant_key();
        let ab_maj = c_maj.chromatic_mediant_key();

        // Closely related modulation (C -> G) should find a common-chord pivot
        let bridge_dom = find_pivot_bridge(&c_maj, &g_maj);
        assert!(bridge_dom.pivot_in_old_key, "C -> G should use a diatonic common-chord pivot");

        // Chromatic mediant (C -> Ab) should use a direct V7 bridge
        let bridge_med = find_pivot_bridge(&c_maj, &ab_maj);
        assert!(!bridge_med.pivot_in_old_key, "C -> Ab should use a direct V7 bridge");

        let mut template = PieceTemplate::romantic_16_bar(c_maj);
        template.apply_pivot_modulation(8, g_maj);
        assert!(template.bars[7].is_pivot);
        assert_eq!(template.effective_key(6), c_maj);
        assert_eq!(template.effective_key(8), g_maj);
        assert_eq!(template.effective_key(15), g_maj);

        let lib = FragmentLibrary::for_style(StylePack::Romantic);
        let comp = solve(&template, &lib, &SolverConfig::default()).expect("modulated piece solves");
        assert_eq!(comp.tracks[&VoiceRole::Melody].len(), 16);
    }

    #[test]
    fn non_four_four_time_signatures_realize_and_fill_bars_cleanly() {
        let lib = FragmentLibrary::for_style(StylePack::Romantic);
        for ts in [
            TimeSignature::THREE_FOUR,
            TimeSignature::SIX_EIGHT,
            TimeSignature::FIVE_FOUR,
            TimeSignature::SEVEN_EIGHT,
        ] {
            let mut template = PieceTemplate::classical_8_bar(Key::new(PitchClass::C, Mode::Major));
            template.time_signature = ts;
            let bar_ticks = ts.bar_ticks();
            let comp = solve(&template, &lib, &SolverConfig::default())
                .unwrap_or_else(|e| panic!("time sig {ts} failed: {e}"));
            for bar in &comp.tracks[&VoiceRole::Melody] {
                assert!(!bar.notes.is_empty());
                for n in &bar.notes {
                    assert!(
                        n.offset + n.duration <= bar_ticks,
                        "note exceeded bar length in {ts}: {}+{} > {bar_ticks}",
                        n.offset,
                        n.duration
                    );
                }
            }
            if ts == TimeSignature::FIVE_FOUR {
                // Verify 5/4 bars actually extend notes past beat 4 (1920 ticks)
                let has_fifth_beat = comp.tracks[&VoiceRole::Melody]
                    .iter()
                    .any(|b| b.notes.iter().any(|n| n.offset + n.duration > 1920));
                assert!(has_fifth_beat, "5/4 should fill into the 5th beat");
            }
        }
    }

    #[test]
    fn all_variation_kinds_generate_valid_sections_from_theme() {
        let lib = FragmentLibrary::for_style(StylePack::Classical);
        let tpl = PieceTemplate::classical_8_bar(Key::new(PitchClass::C, Mode::Major));
        let cfg = SolverConfig::default();
        let theme = solve(&tpl, &lib, &cfg).unwrap();

        for &kind in VariationKind::ALL {
            let (var_tpl, var_comp) = create_variation(&theme, &lib, &cfg, kind)
                .unwrap_or_else(|e| panic!("variation {kind:?} failed: {e}"));
            assert_eq!(var_tpl.bars.len(), 8);
            assert_eq!(var_comp.tracks[&VoiceRole::Melody].len(), 8);
            if kind == VariationKind::ParallelMode {
                assert_eq!(var_tpl.key.mode, Mode::HarmonicMinor);
            }
            if kind == VariationKind::AdagioSparse {
                assert!(var_tpl.bpm < tpl.bpm);
            }
        }
    }

    #[test]
    fn canon_and_fugue_engine_builds_valid_three_voice_counterpoint() {
        let lib = FragmentLibrary::for_style(StylePack::Baroque);
        let tpl = PieceTemplate::baroque_12_bar(Key::new(PitchClass::G, Mode::HarmonicMinor));
        let theme = solve(&tpl, &lib, &SolverConfig::default()).unwrap();

        for &kind in CounterpointKind::ALL {
            let (cp_tpl, cp_comp) = create_counterpoint(&theme, kind);
            let n = cp_tpl.bars.len();
            assert_eq!(cp_comp.tracks[&VoiceRole::Melody].len(), n);
            assert_eq!(cp_comp.tracks[&VoiceRole::Accompaniment].len(), n);
            assert_eq!(cp_comp.tracks[&VoiceRole::Bass].len(), n);

            if kind == CounterpointKind::Fugue3Voice {
                assert_eq!(n, 12);
                // Bar 1: Soprano subject alone (Alto & Bass resting)
                assert!(!cp_comp.tracks[&VoiceRole::Melody][0].notes.is_empty());
                assert!(cp_comp.tracks[&VoiceRole::Accompaniment][0].notes.is_empty());
                assert!(cp_comp.tracks[&VoiceRole::Bass][0].notes.is_empty());
                // Bar 3: Alto Answer enters while Bass still rests
                assert!(!cp_comp.tracks[&VoiceRole::Accompaniment][2].notes.is_empty());
                assert!(cp_comp.tracks[&VoiceRole::Bass][2].notes.is_empty());
                // Bar 5: All 3 voices active!
                assert!(!cp_comp.tracks[&VoiceRole::Bass][4].notes.is_empty());
            }
        }
    }
}
