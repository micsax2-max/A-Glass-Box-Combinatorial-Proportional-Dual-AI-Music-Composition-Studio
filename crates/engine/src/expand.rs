use crate::fragment::{Fragment, FragmentLibrary, StylePack, TensionMetrics};
use crate::theory::{HarmonicFunction, PitchAnchor, RelativeNote, Tick, VoiceRole, PPQN};

/// Expands a style's base TOML library by an order of magnitude (~180–220 fragments per style)
/// using music-theory-grounded rhythmic cells, melodic contours, chord-tone voicings, and
/// style-idiomatic bass/accompaniment patterns.
pub fn expand_style_pack(style: StylePack, lib: &mut FragmentLibrary) {
    let mut generated = Vec::new();
    generate_melody_bank(style, &mut generated);
    generate_accomp_bank(style, &mut generated);
    generate_bass_bank(style, &mut generated);

    for frag in generated {
        if !lib.fragments.iter().any(|f| f.id == frag.id) {
            lib.fragments.push(frag);
        }
    }
}

/// Generates 4 musical variations (Inversion, Ornamental Lift, Syncopated Shift, Passing Fill)
/// from any hand-crafted or user-sketched melodic fragment.
pub fn generate_motif_variations(base: &Fragment) -> Vec<Fragment> {
    let mut out = Vec::new();
    if base.notes.is_empty() {
        return out;
    }

    // 1. Melodic Inversion around the first note's degree/index
    let mut inv = base.clone();
    inv.id = format!("{}_inv", base.id);
    inv.tension = None;
    let pivot = anchor_numeric(&base.notes[0].pitch);
    for n in &mut inv.notes {
        n.pitch = invert_anchor(n.pitch, pivot);
    }
    out.push(inv);

    // 2. High-energy / Climax Lift (octave_offset + 1, slightly brighter velocity)
    let mut lift = base.clone();
    lift.id = format!("{}_lift", base.id);
    lift.tension = None;
    for n in &mut lift.notes {
        n.octave_offset = (n.octave_offset + 1).min(2);
        n.velocity = n.velocity.saturating_add(10).min(112);
    }
    out.push(lift);

    // 3. Rhythmic Ornamentation (splits longer notes >= 480 into dotted + neighbor/step motion)
    let mut orn = base.clone();
    orn.id = format!("{}_orn", base.id);
    orn.tension = None;
    let mut orn_notes = Vec::new();
    for n in &base.notes {
        if n.duration >= PPQN && !matches!(n.pitch, PitchAnchor::Rest) {
            let first_dur = n.duration * 3 / 4;
            let tail_dur = n.duration - first_dur;
            let mut a = n.clone();
            a.duration = first_dur;
            let mut b = n.clone();
            b.offset = n.offset + first_dur;
            b.duration = tail_dur.max(PPQN / 4);
            b.pitch = step_anchor(n.pitch, 1);
            b.velocity = n.velocity.saturating_sub(6).max(48);
            orn_notes.push(a);
            orn_notes.push(b);
        } else {
            orn_notes.push(n.clone());
        }
    }
    orn.notes = orn_notes;
    out.push(orn);

    // 4. Retrograde (reversed pitch contour over the same rhythmic skeleton)
    let mut retro = base.clone();
    retro.id = format!("{}_retro", base.id);
    retro.tension = None;
    let pitches: Vec<PitchAnchor> = base.notes.iter().map(|n| n.pitch).collect();
    for (n, &p) in retro.notes.iter_mut().zip(pitches.iter().rev()) {
        n.pitch = p;
    }
    out.push(retro);

    out
}

fn anchor_numeric(p: &PitchAnchor) -> i8 {
    match *p {
        PitchAnchor::ScaleDegree { degree, .. } => degree,
        PitchAnchor::ChordTone { index } => index,
        PitchAnchor::Rest => 0,
    }
}

fn invert_anchor(p: PitchAnchor, pivot: i8) -> PitchAnchor {
    match p {
        PitchAnchor::ScaleDegree { degree, accidental } => PitchAnchor::ScaleDegree {
            degree: (2 * pivot - degree).clamp(-4, 12),
            accidental: -accidental,
        },
        PitchAnchor::ChordTone { index } => PitchAnchor::ChordTone {
            index: (2 * pivot - index).clamp(-2, 6),
        },
        PitchAnchor::Rest => PitchAnchor::Rest,
    }
}

fn step_anchor(p: PitchAnchor, delta: i8) -> PitchAnchor {
    match p {
        PitchAnchor::ScaleDegree { degree, accidental } => PitchAnchor::ScaleDegree {
            degree: degree + delta,
            accidental,
        },
        PitchAnchor::ChordTone { index } => PitchAnchor::ChordTone {
            index: index + delta,
        },
        PitchAnchor::Rest => PitchAnchor::Rest,
    }
}

// ============================================================================
// STRUCTURED MELODY BANK GENERATOR (~110–130 fragments per style)
// ============================================================================

struct RhythmPattern {
    tag: &'static str,
    /// `(offset_ticks, duration_ticks)` pairs within a 1920-tick 4/4 bar.
    slots: &'static [(Tick, Tick)],
    base_tension: f32,
}

struct ContourPattern {
    tag: &'static str,
    /// Chord-tone or scale-degree sequence cycled/sampled across the rhythm slots.
    anchors: [PitchAnchor; 8],
    dissonance_bias: f32,
    register_bias: f32,
}

const fn ct(index: i8) -> PitchAnchor {
    PitchAnchor::ChordTone { index }
}

const fn sd(degree: i8) -> PitchAnchor {
    PitchAnchor::ScaleDegree {
        degree,
        accidental: 0,
    }
}

const fn sda(degree: i8, accidental: i8) -> PitchAnchor {
    PitchAnchor::ScaleDegree { degree, accidental }
}

fn style_melody_rhythms(style: StylePack) -> &'static [RhythmPattern] {
    match style {
        StylePack::Classical | StylePack::Fusion => &[
            RhythmPattern { tag: "half_pair", slots: &[(0, 960), (960, 960)], base_tension: 0.18 },
            RhythmPattern { tag: "dotted_grace", slots: &[(0, 720), (720, 240), (960, 480), (1440, 480)], base_tension: 0.34 },
            RhythmPattern { tag: "quarter_walk", slots: &[(0, 480), (480, 480), (960, 480), (1440, 480)], base_tension: 0.44 },
            RhythmPattern { tag: "mozart_turn", slots: &[(0, 480), (480, 240), (720, 240), (960, 480), (1440, 240), (1680, 240)], base_tension: 0.58 },
            RhythmPattern { tag: "eighth_cantabile", slots: &[(0, 240), (240, 240), (480, 480), (960, 240), (1200, 240), (1440, 480)], base_tension: 0.64 },
            RhythmPattern { tag: "eighth_run", slots: &[(0, 240), (240, 240), (480, 240), (720, 240), (960, 240), (1200, 240), (1440, 240), (1680, 240)], base_tension: 0.78 },
            RhythmPattern { tag: "bravura_16th", slots: &[(0, 240), (240, 120), (360, 120), (480, 240), (720, 240), (960, 240), (1200, 120), (1320, 120), (1440, 240), (1680, 240)], base_tension: 0.90 },
        ],
        StylePack::Beethoven => &[
            RhythmPattern { tag: "adagio_noble", slots: &[(0, 960), (960, 480), (1440, 480)], base_tension: 0.22 },
            RhythmPattern { tag: "hymn_quarter", slots: &[(0, 480), (480, 480), (960, 480), (1440, 480)], base_tension: 0.40 },
            RhythmPattern { tag: "allegretto_dactyl", slots: &[(0, 480), (480, 240), (720, 240), (960, 480), (1440, 480)], base_tension: 0.54 },
            RhythmPattern { tag: "fate_knock", slots: &[(240, 240), (480, 240), (720, 240), (960, 960)], base_tension: 0.72 },
            RhythmPattern { tag: "sfz_march", slots: &[(0, 720), (720, 240), (960, 240), (1200, 240), (1440, 480)], base_tension: 0.68 },
            RhythmPattern { tag: "eroica_surge", slots: &[(0, 240), (240, 240), (480, 240), (720, 240), (960, 480), (1440, 240), (1680, 240)], base_tension: 0.82 },
            RhythmPattern { tag: "storm_16th", slots: &[(0, 120), (120, 120), (240, 120), (360, 120), (480, 480), (960, 240), (1200, 240), (1440, 240), (1680, 240)], base_tension: 0.94 },
        ],
        StylePack::Tchaikovsky => &[
            RhythmPattern { tag: "waltz_glide", slots: &[(0, 960), (960, 480), (1440, 480)], base_tension: 0.24 },
            RhythmPattern { tag: "waltz_sweep", slots: &[(0, 480), (480, 480), (960, 480), (1440, 480)], base_tension: 0.40 },
            RhythmPattern { tag: "sugar_tiptoe", slots: &[(240, 240), (480, 240), (720, 240), (960, 240), (1200, 240), (1440, 480)], base_tension: 0.56 },
            RhythmPattern { tag: "march_dot", slots: &[(0, 360), (360, 120), (480, 480), (960, 360), (1320, 120), (1440, 480)], base_tension: 0.68 },
            RhythmPattern { tag: "swan_arch", slots: &[(0, 720), (720, 240), (960, 240), (1200, 240), (1440, 480)], base_tension: 0.60 },
            RhythmPattern { tag: "ballet_whirl", slots: &[(0, 240), (240, 240), (480, 240), (720, 240), (960, 240), (1200, 240), (1440, 240), (1680, 240)], base_tension: 0.80 },
            RhythmPattern { tag: "trepak_16th", slots: &[(0, 120), (120, 120), (240, 120), (360, 120), (480, 240), (720, 240), (960, 120), (1080, 120), (1200, 240), (1440, 480)], base_tension: 0.94 },
        ],
        StylePack::Maestro
        | StylePack::Romantic
        | StylePack::Chopin
        | StylePack::Mendelssohn
        | StylePack::Puccini => &[
            RhythmPattern { tag: "nocturne_long", slots: &[(0, 1200), (1200, 240), (1440, 480)], base_tension: 0.18 },
            RhythmPattern { tag: "sigh_arch", slots: &[(0, 720), (720, 240), (960, 720), (1680, 240)], base_tension: 0.34 },
            RhythmPattern { tag: "rubato_swell", slots: &[(0, 480), (480, 240), (720, 240), (960, 960)], base_tension: 0.44 },
            RhythmPattern { tag: "ballade_pulse", slots: &[(0, 480), (480, 480), (960, 240), (1200, 240), (1440, 480)], base_tension: 0.56 },
            RhythmPattern { tag: "appogg_wave", slots: &[(0, 240), (240, 240), (480, 480), (960, 240), (1200, 240), (1440, 240), (1680, 240)], base_tension: 0.70 },
            RhythmPattern { tag: "passion_surge", slots: &[(0, 240), (240, 240), (480, 240), (720, 240), (960, 240), (1200, 240), (1440, 240), (1680, 240)], base_tension: 0.82 },
            RhythmPattern { tag: "cadenza_cascade", slots: &[(0, 480), (480, 120), (600, 120), (720, 120), (840, 120), (960, 240), (1200, 240), (1440, 240), (1680, 240)], base_tension: 0.93 },
        ],
        StylePack::Baroque | StylePack::Bach => &[
            RhythmPattern { tag: "choral_half", slots: &[(0, 960), (960, 480), (1440, 480)], base_tension: 0.22 },
            RhythmPattern { tag: "sarabande_dot", slots: &[(0, 480), (480, 720), (1200, 240), (1440, 480)], base_tension: 0.36 },
            RhythmPattern { tag: "invention_4", slots: &[(0, 480), (480, 240), (720, 240), (960, 480), (1440, 480)], base_tension: 0.48 },
            RhythmPattern { tag: "motor_8th", slots: &[(0, 240), (240, 240), (480, 240), (720, 240), (960, 240), (1200, 240), (1440, 240), (1680, 240)], base_tension: 0.68 },
            RhythmPattern { tag: "bach_seq_16a", slots: &[(0, 120), (120, 120), (240, 120), (360, 120), (480, 240), (720, 240), (960, 240), (1200, 240), (1440, 480)], base_tension: 0.78 },
            RhythmPattern { tag: "bach_seq_16b", slots: &[(0, 240), (240, 240), (480, 120), (600, 120), (720, 120), (840, 120), (960, 240), (1200, 240), (1440, 240), (1680, 240)], base_tension: 0.84 },
            RhythmPattern { tag: "toccata_16", slots: &[(0, 120), (120, 120), (240, 120), (360, 120), (480, 120), (600, 120), (720, 120), (840, 120), (960, 240), (1200, 240), (1440, 240), (1680, 240)], base_tension: 0.94 },
        ],
        StylePack::Jazz => &[
            RhythmPattern { tag: "ballad_space", slots: &[(0, 800), (960, 880)], base_tension: 0.20 },
            RhythmPattern { tag: "cool_sync", slots: &[(320, 600), (960, 460), (1440, 440)], base_tension: 0.34 },
            RhythmPattern { tag: "charleston_mel", slots: &[(0, 440), (800, 460), (1280, 160), (1440, 440)], base_tension: 0.48 },
            RhythmPattern { tag: "swing_phrase", slots: &[(0, 300), (320, 150), (480, 460), (960, 300), (1280, 150), (1440, 440)], base_tension: 0.62 },
            RhythmPattern { tag: "bop_line_a", slots: &[(0, 300), (320, 150), (480, 300), (800, 150), (960, 460), (1440, 300), (1760, 150)], base_tension: 0.78 },
            RhythmPattern { tag: "bop_line_b", slots: &[(0, 300), (320, 150), (480, 300), (800, 150), (960, 300), (1280, 150), (1440, 300), (1760, 150)], base_tension: 0.90 },
        ],
        StylePack::Ambient | StylePack::Debussy => &[
            RhythmPattern { tag: "stillness", slots: &[(0, 1860)], base_tension: 0.14 },
            RhythmPattern { tag: "horizon_two", slots: &[(0, 960), (960, 920)], base_tension: 0.26 },
            RhythmPattern { tag: "float_asym", slots: &[(0, 1440), (1440, 440)], base_tension: 0.32 },
            RhythmPattern { tag: "drift_three", slots: &[(0, 720), (720, 720), (1440, 440)], base_tension: 0.46 },
            RhythmPattern { tag: "pulse_four", slots: &[(0, 460), (480, 460), (960, 460), (1440, 460)], base_tension: 0.62 },
            RhythmPattern { tag: "glass_ripple", slots: &[(0, 240), (240, 240), (480, 460), (960, 240), (1200, 240), (1440, 460)], base_tension: 0.76 },
            RhythmPattern { tag: "shimmer_bloom", slots: &[(0, 240), (240, 240), (480, 240), (720, 240), (960, 240), (1200, 240), (1440, 240), (1680, 240)], base_tension: 0.88 },
        ],
    }
}

fn style_melody_contours(style: StylePack) -> Vec<ContourPattern> {
    match style {
        StylePack::Maestro | StylePack::Fusion => vec![
            ContourPattern { tag: "cross_arch", anchors: [ct(0), ct(1), ct(2), ct(3), ct(2), sd(4), ct(1), ct(0)], dissonance_bias: 0.24, register_bias: 0.58 },
            ContourPattern { tag: "cross_lydian", anchors: [ct(2), sda(3, 1), ct(2), ct(3), sd(5), ct(2), ct(1), ct(0)], dissonance_bias: 0.42, register_bias: 0.68 },
            ContourPattern { tag: "cross_jazz", anchors: [ct(3), ct(2), ct(1), sd(8), ct(3), ct(2), ct(1), ct(2)], dissonance_bias: 0.52, register_bias: 0.72 },
        ],
        StylePack::Classical | StylePack::Baroque | StylePack::Bach => vec![
            ContourPattern { tag: "arch", anchors: [ct(0), ct(1), ct(2), ct(3), ct(2), ct(1), ct(2), ct(1)], dissonance_bias: 0.12, register_bias: 0.50 },
            ContourPattern { tag: "desc", anchors: [ct(3), ct(2), ct(1), ct(0), ct(1), ct(2), ct(1), ct(0)], dissonance_bias: 0.15, register_bias: 0.45 },
            ContourPattern { tag: "turn", anchors: [ct(1), ct(2), ct(1), ct(0), ct(1), ct(2), ct(3), ct(2)], dissonance_bias: 0.22, register_bias: 0.55 },
            ContourPattern { tag: "scalar", anchors: [sd(0), sd(1), sd(2), sd(3), sd(4), sd(3), sd(2), sd(1)], dissonance_bias: 0.30, register_bias: 0.52 },
            ContourPattern { tag: "susp", anchors: [sd(4), ct(1), ct(2), sd(5), ct(2), ct(1), sd(3), ct(1)], dissonance_bias: 0.48, register_bias: 0.62 },
            ContourPattern { tag: "leap_step", anchors: [ct(0), ct(2), sd(5), sd(4), ct(1), ct(3), sd(6), ct(2)], dissonance_bias: 0.38, register_bias: 0.70 },
        ],
        StylePack::Beethoven => vec![
            ContourPattern { tag: "heroic_triad", anchors: [ct(0), ct(1), ct(2), ct(3), ct(2), ct(1), ct(2), ct(0)], dissonance_bias: 0.16, register_bias: 0.66 },
            ContourPattern { tag: "fate_drop", anchors: [ct(2), ct(2), ct(2), ct(1), ct(1), ct(1), ct(1), ct(0)], dissonance_bias: 0.34, register_bias: 0.58 },
            ContourPattern { tag: "joy_step", anchors: [sd(2), sd(2), sd(3), sd(4), sd(4), sd(3), sd(2), sd(1)], dissonance_bias: 0.14, register_bias: 0.54 },
            ContourPattern { tag: "sfz_leap", anchors: [ct(0), ct(3), sd(6), ct(3), ct(2), ct(4), ct(3), ct(2)], dissonance_bias: 0.42, register_bias: 0.78 },
            ContourPattern { tag: "elise_chrom", anchors: [sd(4), sda(3, 1), sd(4), sda(3, 1), sd(4), sd(1), sd(3), sd(2)], dissonance_bias: 0.56, register_bias: 0.64 },
        ],
        StylePack::Tchaikovsky => vec![
            ContourPattern { tag: "waltz_soar", anchors: [ct(0), ct(1), ct(2), ct(3), ct(2), ct(1), ct(2), ct(0)], dissonance_bias: 0.14, register_bias: 0.64 },
            ContourPattern { tag: "swan_tragic", anchors: [ct(2), ct(0), sd(1), ct(1), sd(3), ct(2), ct(1), ct(0)], dissonance_bias: 0.34, register_bias: 0.62 },
            ContourPattern { tag: "celesta_chrom", anchors: [sd(4), sd(2), sd(4), sda(3, 1), sd(1), sd(2), sd(1), sd(0)], dissonance_bias: 0.44, register_bias: 0.72 },
            ContourPattern { tag: "march_fanf", anchors: [ct(2), ct(2), ct(1), ct(2), ct(0), ct(1), ct(2), ct(3)], dissonance_bias: 0.20, register_bias: 0.68 },
            ContourPattern { tag: "trepak_spin", anchors: [ct(0), ct(1), ct(2), ct(3), ct(4), ct(2), ct(3), ct(1)], dissonance_bias: 0.30, register_bias: 0.82 },
        ],
        StylePack::Romantic | StylePack::Chopin | StylePack::Mendelssohn | StylePack::Puccini => vec![
            ContourPattern { tag: "sigh", anchors: [ct(2), sd(5), ct(2), ct(1), sd(3), ct(1), ct(0), ct(1)], dissonance_bias: 0.32, register_bias: 0.52 },
            ContourPattern { tag: "soar", anchors: [ct(0), ct(2), ct(3), sd(6), ct(3), ct(2), ct(1), ct(2)], dissonance_bias: 0.40, register_bias: 0.76 },
            ContourPattern { tag: "chrom_app", anchors: [sda(3, 1), ct(2), ct(1), sda(5, -1), ct(2), ct(3), ct(2), ct(1)], dissonance_bias: 0.62, register_bias: 0.68 },
            ContourPattern { tag: "cantabile", anchors: [ct(1), ct(2), sd(4), ct(2), ct(1), ct(0), ct(1), ct(2)], dissonance_bias: 0.25, register_bias: 0.50 },
            ContourPattern { tag: "cascade", anchors: [ct(3), ct(4), ct(3), ct(2), ct(3), ct(2), ct(1), ct(0)], dissonance_bias: 0.45, register_bias: 0.80 },
        ],
        StylePack::Jazz => vec![
            ContourPattern { tag: "guide7", anchors: [ct(3), ct(2), ct(1), ct(3), ct(2), ct(1), ct(2), ct(3)], dissonance_bias: 0.48, register_bias: 0.58 },
            ContourPattern { tag: "ninth_arch", anchors: [ct(1), ct(2), ct(3), sd(8), ct(3), ct(2), ct(1), ct(2)], dissonance_bias: 0.55, register_bias: 0.70 },
            ContourPattern { tag: "blue_bend", anchors: [ct(3), sda(2, -1), ct(1), ct(0), ct(2), ct(3), ct(2), ct(1)], dissonance_bias: 0.68, register_bias: 0.60 },
            ContourPattern { tag: "enclosure", anchors: [sd(1), sda(6, -1), ct(0), ct(1), ct(2), ct(3), ct(2), ct(1)], dissonance_bias: 0.62, register_bias: 0.64 },
            ContourPattern { tag: "cool_drop", anchors: [ct(3), ct(1), ct(2), ct(0), ct(1), ct(3), ct(2), ct(1)], dissonance_bias: 0.40, register_bias: 0.52 },
        ],
        StylePack::Debussy => vec![
            ContourPattern { tag: "pent_sigh", anchors: [sd(4), sd(2), sd(1), sd(2), sd(0), sd(2), sd(4), sd(2)], dissonance_bias: 0.16, register_bias: 0.56 },
            ContourPattern { tag: "lydian_mist", anchors: [ct(2), sda(3, 1), ct(2), ct(3), ct(2), sda(3, 1), ct(1), ct(0)], dissonance_bias: 0.36, register_bias: 0.68 },
            ContourPattern { tag: "whole_tone", anchors: [sd(0), sd(1), sd(2), sda(3, 1), sda(4, 1), sda(3, 1), sd(2), sd(1)], dissonance_bias: 0.58, register_bias: 0.64 },
            ContourPattern { tag: "water_arc", anchors: [ct(0), ct(2), ct(3), ct(4), ct(3), ct(2), ct(3), ct(1)], dissonance_bias: 0.24, register_bias: 0.78 },
            ContourPattern { tag: "faun_chrom", anchors: [sda(3, 1), sd(3), sd(2), sd(1), sd(2), sd(4), sd(2), sd(1)], dissonance_bias: 0.52, register_bias: 0.62 },
        ],
        StylePack::Ambient => vec![
            ContourPattern { tag: "fifth_glow", anchors: [ct(2), ct(3), ct(2), ct(0), ct(2), ct(3), ct(1), ct(2)], dissonance_bias: 0.18, register_bias: 0.55 },
            ContourPattern { tag: "lydian_halo", anchors: [ct(0), sd(3), ct(2), ct(3), ct(2), sd(3), ct(1), ct(0)], dissonance_bias: 0.30, register_bias: 0.65 },
            ContourPattern { tag: "pendulum", anchors: [ct(2), ct(1), ct(3), ct(1), ct(2), ct(0), ct(3), ct(2)], dissonance_bias: 0.22, register_bias: 0.60 },
            ContourPattern { tag: "bloom_up", anchors: [ct(0), ct(1), ct(2), ct(3), ct(4), ct(3), ct(2), ct(3)], dissonance_bias: 0.26, register_bias: 0.78 },
        ],
    }
}

fn generate_melody_bank(style: StylePack, out: &mut Vec<Fragment>) {
    let prefix = style_prefix(style);
    let rhythms = style_melody_rhythms(style);
    let contours = style_melody_contours(style);

    let func_sets: &[(&str, &[HarmonicFunction], i8)] = &[
        ("ton", &[HarmonicFunction::Tonic], 0),
        ("pre", &[HarmonicFunction::Predominant], 0),
        ("dom", &[HarmonicFunction::Dominant], 0),
    ];

    for (r_idx, r) in rhythms.iter().enumerate() {
        for (c_idx, c) in contours.iter().enumerate() {
            // Assign each (rhythm, contour) to 2 harmonic functions or rotate cleanly to produce ~85-110 distinct melodies
            for &(f_tag, funcs, oct_adj) in func_sets {
                // Keep pool dense yet varied (skip a few redundant combinations only if huge)
                let shift = ((r_idx + c_idx) % c.anchors.len()) as usize;
                let base_vel = (66.0 + r.base_tension * 34.0).clamp(58.0, 106.0) as u8;

                let notes: Vec<RelativeNote> = r
                    .slots
                    .iter()
                    .enumerate()
                    .map(|(i, &(offset, duration))| {
                        let anchor = c.anchors[(i + shift) % c.anchors.len()];
                        let accent = if offset % PPQN == 0 { 4 } else { 0 };
                        RelativeNote {
                            offset,
                            duration,
                            pitch: anchor,
                            octave_offset: 1 + oct_adj,
                            velocity: base_vel.saturating_add(accent).min(112),
                        }
                    })
                    .collect();

                let overall = (0.55 * r.base_tension + 0.25 * c.dissonance_bias + 0.20 * c.register_bias)
                    .clamp(0.12, 0.96);

                out.push(Fragment {
                    id: format!("{prefix}_mel_{f_tag}_{}_{}", r.tag, c.tag),
                    role: VoiceRole::Melody,
                    length: PPQN * 4,
                    functions: funcs.to_vec(),
                    tension: Some(TensionMetrics {
                        overall,
                        density: r.base_tension,
                        dissonance: c.dissonance_bias,
                        register: c.register_bias,
                    }),
                    notes,
                    allow_tail_glue: true,
                });
            }
        }
    }

    // Add 6 dedicated Cadential melody resolutions per style across low..moderate tension
    let cadences: &[(&str, &[(Tick, Tick, PitchAnchor)], f32)] = &[
        ("cad_whole", &[(0, 1880, ct(0))], 0.12),
        ("cad_2_1", &[(0, 480, sd(1)), (480, 1400, ct(0))], 0.16),
        ("cad_7_1", &[(0, 480, sd(-1)), (480, 1400, ct(0))], 0.20),
        ("cad_3_2_1", &[(0, 480, ct(1)), (480, 480, sd(1)), (960, 920, ct(0))], 0.24),
        ("cad_5_3_1", &[(0, 480, ct(2)), (480, 480, ct(1)), (960, 920, ct(0))], 0.28),
        ("cad_turn_1", &[(0, 240, sd(1)), (240, 240, ct(0)), (480, 240, sd(-1)), (720, 1160, ct(0))], 0.34),
    ];
    for &(tag, spec, t) in cadences {
        let notes = spec
            .iter()
            .map(|&(offset, duration, pitch)| RelativeNote {
                offset,
                duration,
                pitch,
                octave_offset: 1,
                velocity: 74,
            })
            .collect();
        out.push(Fragment {
            id: format!("{prefix}_mel_{tag}"),
            role: VoiceRole::Melody,
            length: PPQN * 4,
            functions: vec![HarmonicFunction::Cadential, HarmonicFunction::Tonic],
            tension: Some(TensionMetrics {
                overall: t,
                density: t,
                dissonance: 0.10,
                register: 0.36,
            }),
            notes,
            allow_tail_glue: false,
        });
    }
}

// ============================================================================
// ACCOMPANIMENT BANK (~24–30 fragments per style)
// ============================================================================

fn generate_accomp_bank(style: StylePack, out: &mut Vec<Fragment>) {
    let prefix = style_prefix(style);
    let all_funcs = vec![
        HarmonicFunction::Tonic,
        HarmonicFunction::Predominant,
        HarmonicFunction::Dominant,
    ];
    let with_cad = vec![
        HarmonicFunction::Tonic,
        HarmonicFunction::Predominant,
        HarmonicFunction::Dominant,
        HarmonicFunction::Cadential,
    ];

    // 1. Sustained & half-note voicings (low tension 0.14..0.32)
    let pad_voicings: &[(&str, &[i8], f32)] = &[
        ("pad_open5", &[0, 2], 0.14),
        ("pad_triad", &[0, 1, 2], 0.18),
        ("pad_inv1", &[1, 2, 3], 0.22),
        ("pad_seventh", &[0, 1, 3], 0.28),
    ];
    for &(tag, tones, t) in pad_voicings {
        let notes = tones
            .iter()
            .map(|&idx| RelativeNote {
                offset: 0,
                duration: 1860,
                pitch: ct(idx),
                octave_offset: 0,
                velocity: 56,
            })
            .collect();
        out.push(Fragment {
            id: format!("{prefix}_acc_{tag}"),
            role: VoiceRole::Accompaniment,
            length: PPQN * 4,
            functions: with_cad.clone(),
            tension: Some(TensionMetrics { overall: t, density: 0.12, dissonance: 0.12, register: 0.42 }),
            notes,
            allow_tail_glue: false,
        });
    }

    // 2. Quarter-note & syncopated comping patterns (medium tension 0.38..0.66)
    let mid_patterns: &[(&str, &[(Tick, Tick, i8)], f32)] = match style {
        StylePack::Jazz => &[
            ("comp_2_4", &[(480, 400, 1), (480, 400, 3), (1440, 400, 1), (1440, 400, 3)], 0.42),
            ("comp_and2", &[(0, 440, 1), (0, 440, 3), (800, 440, 1), (800, 440, 2), (800, 440, 3)], 0.52),
            ("comp_push", &[(320, 440, 1), (320, 440, 3), (1280, 560, 1), (1280, 560, 2), (1280, 560, 3)], 0.64),
            ("comp_walk", &[(0, 420, 1), (480, 420, 2), (960, 420, 3), (1440, 420, 2)], 0.56),
        ],
        StylePack::Beethoven => &[
            ("march_chords", &[(0, 440, 0), (0, 440, 2), (480, 220, 1), (720, 220, 2), (960, 440, 0), (1440, 440, 1)], 0.46),
            ("eroica_horn", &[(0, 920, 0), (0, 920, 2), (960, 440, 1), (1440, 440, 2)], 0.38),
            ("sym_pulse", &[(0, 440, 0), (480, 440, 2), (960, 440, 1), (1440, 440, 2)], 0.54),
            ("sfz_strings", &[(0, 220, 0), (240, 220, 1), (480, 440, 2), (960, 220, 0), (1200, 220, 1), (1440, 440, 3)], 0.64),
        ],
        StylePack::Tchaikovsky => &[
            ("waltz_23", &[(480, 320, 0), (480, 320, 2), (960, 320, 1), (960, 320, 2), (1440, 320, 0)], 0.38),
            ("pizz_bounce", &[(240, 180, 1), (480, 180, 2), (720, 180, 1), (960, 180, 2), (1440, 180, 1)], 0.56),
            ("ballroom_sway", &[(0, 440, 0), (480, 440, 1), (480, 440, 2), (960, 440, 1), (960, 440, 2), (1440, 440, 2)], 0.46),
            ("march_chords", &[(0, 320, 0), (0, 320, 2), (480, 320, 1), (960, 320, 0), (960, 320, 2), (1440, 320, 2)], 0.64),
        ],
        StylePack::Maestro
        | StylePack::Romantic
        | StylePack::Chopin
        | StylePack::Mendelssohn
        | StylePack::Puccini => &[
            ("waltz_roll", &[(0, 460, 0), (480, 460, 1), (480, 460, 2), (960, 460, 0), (1440, 460, 1), (1440, 460, 2)], 0.40),
            ("nocturne_arp4", &[(0, 460, 0), (480, 460, 2), (960, 460, 3), (1440, 460, 2)], 0.48),
            ("lyrical_triad", &[(0, 920, 0), (480, 460, 1), (960, 460, 2), (1440, 460, 1)], 0.36),
            ("swell_chord4", &[(0, 440, 0), (0, 440, 1), (480, 440, 2), (960, 440, 1), (960, 440, 2), (1440, 440, 3)], 0.62),
        ],
        _ => &[
            ("pulse_0121", &[(0, 440, 0), (480, 440, 1), (960, 440, 2), (1440, 440, 1)], 0.42),
            ("pulse_0212", &[(0, 440, 0), (480, 440, 2), (960, 440, 1), (1440, 440, 2)], 0.48),
            ("pulse_2101", &[(0, 440, 2), (480, 440, 1), (960, 440, 0), (1440, 440, 1)], 0.54),
            ("sync_offbeat", &[(240, 440, 1), (720, 440, 2), (1200, 440, 1), (1680, 220, 2)], 0.62),
        ],
    };
    for &(tag, spec, t) in mid_patterns {
        let notes = spec
            .iter()
            .map(|&(offset, duration, idx)| RelativeNote {
                offset,
                duration,
                pitch: ct(idx),
                octave_offset: 0,
                velocity: 64,
            })
            .collect();
        out.push(Fragment {
            id: format!("{prefix}_acc_{tag}"),
            role: VoiceRole::Accompaniment,
            length: PPQN * 4,
            functions: all_funcs.clone(),
            tension: Some(TensionMetrics { overall: t, density: t, dissonance: 0.18, register: 0.50 }),
            notes,
            allow_tail_glue: false,
        });
    }

    // 3. Eighth-note broken-chord / Alberti / sweeping arpeggio patterns (high tension 0.68..0.94)
    let arp_seqs: &[(&str, [i8; 8], f32)] = &[
        ("arp_alberti_a", [0, 2, 1, 2, 0, 2, 1, 2], 0.68),
        ("arp_alberti_b", [0, 1, 2, 1, 0, 1, 2, 1], 0.72),
        ("arp_rise_fall", [0, 1, 2, 3, 2, 1, 2, 1], 0.78),
        ("arp_wide_wave", [0, 2, 3, 2, 1, 2, 3, 2], 0.82),
        ("arp_desc_shimmer", [3, 2, 1, 0, 2, 1, 2, 3], 0.86),
        ("arp_climax_sweep", [0, 1, 2, 3, 4, 3, 2, 3], 0.92),
    ];
    for &(tag, seq, t) in arp_seqs {
        let notes = seq
            .iter()
            .enumerate()
            .map(|(i, &idx)| RelativeNote {
                offset: i as Tick * 240,
                duration: 220,
                pitch: ct(idx),
                octave_offset: 0,
                velocity: (64.0 + t * 18.0) as u8,
            })
            .collect();
        out.push(Fragment {
            id: format!("{prefix}_acc_{tag}"),
            role: VoiceRole::Accompaniment,
            length: PPQN * 4,
            functions: all_funcs.clone(),
            tension: Some(TensionMetrics { overall: t, density: 0.82, dissonance: 0.24, register: 0.60 }),
            notes,
            allow_tail_glue: false,
        });
    }
}

// ============================================================================
// BASS BANK (~18–24 fragments per style)
// ============================================================================

fn generate_bass_bank(style: StylePack, out: &mut Vec<Fragment>) {
    let prefix = style_prefix(style);
    let all_funcs = vec![
        HarmonicFunction::Tonic,
        HarmonicFunction::Predominant,
        HarmonicFunction::Dominant,
    ];
    let with_cad = vec![
        HarmonicFunction::Tonic,
        HarmonicFunction::Predominant,
        HarmonicFunction::Dominant,
        HarmonicFunction::Cadential,
    ];

    let patterns: &[(&str, &[(Tick, Tick, i8, i8)], f32, bool)] = &[
        ("whole_root", &[(0, 1880, 0, 0)], 0.14, true),
        ("whole_oct", &[(0, 1880, 0, 0), (0, 1880, 0, 1)], 0.22, true),
        ("half_1_5", &[(0, 940, 0, 0), (960, 940, 2, 0)], 0.30, false),
        ("half_1_3", &[(0, 940, 0, 0), (960, 940, 1, 0)], 0.34, false),
        ("half_1_8", &[(0, 940, 0, 0), (960, 940, 0, 1)], 0.38, false),
        ("dot_root_5", &[(0, 1420, 0, 0), (1440, 460, 2, 0)], 0.42, false),
        ("cello_1_5_3", &[(0, 940, 0, 0), (960, 460, 2, 0), (1440, 460, 1, 0)], 0.48, false),
        ("walk_1232", &[(0, 460, 0, 0), (480, 460, 1, 0), (960, 460, 2, 0), (1440, 460, 1, 0)], 0.58, false),
        ("walk_1323", &[(0, 460, 0, 0), (480, 460, 2, 0), (960, 460, 1, 0), (1440, 460, 2, 0)], 0.62, false),
        ("walk_1234", &[(0, 460, 0, 0), (480, 460, 1, 0), (960, 460, 2, 0), (1440, 460, 3, 0)], 0.68, false),
        ("walk_desc", &[(0, 460, 3, 0), (480, 460, 2, 0), (960, 460, 1, 0), (1440, 460, 0, 0)], 0.72, false),
        ("drive_oct_a", &[(0, 230, 0, 0), (240, 230, 0, 1), (480, 230, 2, 0), (720, 230, 0, 1), (960, 230, 0, 0), (1200, 230, 1, 0), (1440, 230, 2, 0), (1680, 230, 1, 0)], 0.84, false),
        ("drive_oct_b", &[(0, 460, 0, 0), (480, 230, 2, 0), (720, 230, 0, 1), (960, 460, 0, 0), (1440, 230, 2, 0), (1680, 230, 3, 0)], 0.88, false),
        ("drive_pedal8", &[(0, 220, 0, 0), (240, 220, 0, 0), (480, 220, 2, 0), (720, 220, 0, 0), (960, 220, 0, 0), (1200, 220, 1, 0), (1440, 220, 2, 0), (1680, 220, 2, 0)], 0.92, false),
    ];

    for &(tag, spec, t, allow_cad) in patterns {
        let vel_base = (70.0 + t * 22.0) as u8;
        let notes = spec
            .iter()
            .map(|&(offset, duration, idx, oct)| RelativeNote {
                offset,
                duration,
                pitch: ct(idx),
                octave_offset: oct,
                velocity: vel_base,
            })
            .collect();
        out.push(Fragment {
            id: format!("{prefix}_bas_{tag}"),
            role: VoiceRole::Bass,
            length: PPQN * 4,
            functions: if allow_cad { with_cad.clone() } else { all_funcs.clone() },
            tension: Some(TensionMetrics {
                overall: t,
                density: t,
                dissonance: 0.12,
                register: 0.35 + t * 0.15,
            }),
            notes,
            allow_tail_glue: false,
        });
    }
}

fn style_prefix(style: StylePack) -> &'static str {
    match style {
        StylePack::Maestro => "mst",
        StylePack::Fusion => "fus",
        StylePack::Classical => "cls",
        StylePack::Bach => "bch",
        StylePack::Beethoven => "btv",
        StylePack::Chopin => "chp",
        StylePack::Mendelssohn => "mnd",
        StylePack::Debussy => "deb",
        StylePack::Tchaikovsky => "tch",
        StylePack::Puccini => "puc",
        StylePack::Romantic => "rom",
        StylePack::Baroque => "bar",
        StylePack::Jazz => "jaz",
        StylePack::Ambient => "amb",
    }
}
