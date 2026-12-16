use crate::arc::{BarSlot, PieceTemplate, TensionCurve};
use crate::realize::MidiNoteEvent;
use crate::solver::{SolvedBar, SolvedComposition};
use crate::theory::{Chord, ChordQuality, HarmonicFunction, Key, Tick, VoiceRole, PPQN};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CounterpointKind {
    /// Strict 3-voice canon at the octave (Melody -> Accomp at +1 bar -> Bass at +2 bars).
    CanonOctave,
    /// Tonal 3-voice canon at the 5th/4th (Melody -> Accomp at -5 st -> Bass at -12/-24 st).
    CanonFifth,
    /// Mirror & Augmentation canon (Melody forward, Accomp inverted, Bass augmented 2x).
    MirrorCanon,
    /// 12-bar 3-voice Baroque Fugue (Subject -> Answer + Countersubject -> 3-voice Entry -> Episode -> Stretto -> Cadence).
    Fugue3Voice,
}

impl CounterpointKind {
    pub const ALL: &'static [Self] = &[
        Self::CanonOctave,
        Self::CanonFifth,
        Self::MirrorCanon,
        Self::Fugue3Voice,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CanonOctave => "Canon at the Octave (3-Voice)",
            Self::CanonFifth => "Canon at the Fifth (3-Voice)",
            Self::MirrorCanon => "Mirror & Augmentation Canon",
            Self::Fugue3Voice => "3-Voice Fugue (Expo + Stretto)",
        }
    }

    pub fn short_name(self) -> &'static str {
        match self {
            Self::CanonOctave => "Canon (8ve)",
            Self::CanonFifth => "Canon (5th)",
            Self::MirrorCanon => "Mirror Canon",
            Self::Fugue3Voice => "Fugue 3-Voice",
        }
    }
}

/// Builds a 3-voice Canon or Fugue using the active section's Melody as the thematic Subject.
pub fn create_counterpoint(
    base_comp: &SolvedComposition,
    kind: CounterpointKind,
) -> (PieceTemplate, SolvedComposition) {
    match kind {
        CounterpointKind::CanonOctave => build_canon(base_comp, 0, false, "Canon at the Octave"),
        CounterpointKind::CanonFifth => build_canon(base_comp, -5, false, "Canon at the Fifth"),
        CounterpointKind::MirrorCanon => build_canon(base_comp, 0, true, "Mirror & Augmentation Canon"),
        CounterpointKind::Fugue3Voice => build_fugue_3_voice(base_comp),
    }
}

fn snap_diatonic(key: &Key, midi: i32, low: u8, high: u8) -> u8 {
    let mut m = midi;
    while m < low as i32 {
        m += 12;
    }
    while m > high as i32 {
        m -= 12;
    }
    let m = m.clamp(low as i32, high as i32);
    if key.is_in_scale(m as u8) {
        return m as u8;
    }
    if m + 1 <= high as i32 && key.is_in_scale((m + 1) as u8) {
        return (m + 1) as u8;
    }
    if m - 1 >= low as i32 && key.is_in_scale((m - 1) as u8) {
        return (m - 1) as u8;
    }
    m as u8
}

fn transpose_notes(
    notes: &[MidiNoteEvent],
    semitones: i32,
    key: &Key,
    role: VoiceRole,
    vel_delta: i16,
) -> Vec<MidiNoteEvent> {
    let (low, high) = role.tessitura();
    notes
        .iter()
        .map(|n| MidiNoteEvent {
            offset: n.offset,
            duration: n.duration,
            midi: snap_diatonic(key, n.midi as i32 + semitones, low, high),
            velocity: (n.velocity as i16 + vel_delta).clamp(48, 110) as u8,
        })
        .collect()
}

fn invert_notes(
    notes: &[MidiNoteEvent],
    pivot_midi: i32,
    shift: i32,
    key: &Key,
    role: VoiceRole,
) -> Vec<MidiNoteEvent> {
    let (low, high) = role.tessitura();
    notes
        .iter()
        .map(|n| {
            let mirrored = 2 * pivot_midi - n.midi as i32 + shift;
            MidiNoteEvent {
                offset: n.offset,
                duration: n.duration,
                midi: snap_diatonic(key, mirrored, low, high),
                velocity: n.velocity.saturating_sub(4).max(52),
            }
        })
        .collect()
}

/// Derives a smooth contrary-motion Baroque countersubject against a subject bar.
fn make_countersubject(
    subject: &[MidiNoteEvent],
    key: &Key,
    role: VoiceRole,
    bar_ticks: Tick,
) -> Vec<MidiNoteEvent> {
    let (low, high) = role.tessitura();
    let pivot = subject
        .first()
        .map(|n| n.midi as i32)
        .unwrap_or((low as i32 + high as i32) / 2);

    // Move in complementary rhythm (steady eighths/quarters) & gentle contrary motion
    let mut out = Vec::new();
    let step = PPQN / 2;
    let steps = (bar_ticks / step).max(1);
    for s in 0..steps {
        let off = s * step;
        // Find subject pitch active around `off`
        let subj_m = subject
            .iter()
            .rev()
            .find(|n| n.offset <= off)
            .map(|n| n.midi as i32)
            .unwrap_or(pivot);
        // Aim for a consonant 3rd or 6th in contrary direction
        let target = 2 * pivot - subj_m + if s % 2 == 0 { -3 } else { -5 };
        if s % 2 == 0 || s == steps - 1 {
            out.push(MidiNoteEvent {
                offset: off,
                duration: (step * 2).min(bar_ticks.saturating_sub(off)).max(step),
                midi: snap_diatonic(key, target, low, high),
                velocity: 74,
            });
        }
    }
    out
}

fn make_solved_bar(bar_index: usize, tag: &str, tension: f32, notes: Vec<MidiNoteEvent>) -> SolvedBar {
    SolvedBar {
        bar_index,
        fragment_id: tag.to_string(),
        octave_shift: 0,
        target_tension: tension,
        actual_tension: tension,
        allow_tail_glue: false,
        notes,
    }
}

fn cadence_note(key: &Key, role: VoiceRole, bar_ticks: Tick, chord_idx: i8) -> Vec<MidiNoteEvent> {
    let tonic_chord = key.diatonic_triad(0);
    let midi = crate::theory::PitchAnchor::ChordTone { index: chord_idx }
        .resolve(key, &tonic_chord, role.base_octave(), if role == VoiceRole::Melody { 1 } else { 0 })
        .unwrap_or(60);
    vec![MidiNoteEvent {
        offset: 0,
        duration: bar_ticks.saturating_sub(40).max(PPQN),
        midi,
        velocity: 78,
    }]
}

/// Builds a 3-voice strict, fifth, or mirror/augmentation canon from the base composition's Melody.
fn build_canon(
    base_comp: &SolvedComposition,
    alto_interval: i32,
    mirror: bool,
    title_prefix: &str,
) -> (PieceTemplate, SolvedComposition) {
    let mut tpl = base_comp.template.clone();
    tpl.title = format!("{title_prefix} in {} {:?}", tpl.key.tonic, tpl.key.mode);
    let num_bars = tpl.bars.len().max(4);
    let bar_ticks = tpl.time_signature.bar_ticks();

    let subj_bars: Vec<Vec<MidiNoteEvent>> = base_comp
        .tracks
        .get(&VoiceRole::Melody)
        .map(|bars| bars.iter().map(|b| b.notes.clone()).collect())
        .unwrap_or_default();

    let pivot = subj_bars
        .first()
        .and_then(|v| v.first())
        .map(|n| n.midi as i32)
        .unwrap_or(72);

    let mut mel_out = Vec::with_capacity(num_bars);
    let mut acc_out = Vec::with_capacity(num_bars);
    let mut bas_out = Vec::with_capacity(num_bars);

    for i in 0..num_bars {
        let key = tpl.effective_key(i);
        let t = tpl.target_tension(i);

        if i == num_bars - 1 {
            // Final bar: all 3 voices resolve together on a resonant Tonic chord
            mel_out.push(make_solved_bar(i, "canon_cad_soprano", 0.18, cadence_note(&key, VoiceRole::Melody, bar_ticks, 0)));
            acc_out.push(make_solved_bar(i, "canon_cad_alto", 0.18, cadence_note(&key, VoiceRole::Accompaniment, bar_ticks, 1)));
            bas_out.push(make_solved_bar(i, "canon_cad_bass", 0.18, cadence_note(&key, VoiceRole::Bass, bar_ticks, 0)));
            continue;
        }

        // Voice 1 (Melody / Dux): enters immediately at bar 0
        let dux = subj_bars.get(i).cloned().unwrap_or_default();
        mel_out.push(make_solved_bar(i, "canon_dux", t, dux));

        // Voice 2 (Accompaniment / Comes 1): enters at bar 1 (1-bar delay)
        if i >= 1 {
            let src = subj_bars.get(i - 1).cloned().unwrap_or_default();
            let notes = if mirror {
                invert_notes(&src, pivot, -12, &key, VoiceRole::Accompaniment)
            } else {
                transpose_notes(&src, alto_interval - 12, &key, VoiceRole::Accompaniment, -6)
            };
            let tag = if mirror { "canon_mirror_alto" } else { "canon_comes_alto" };
            acc_out.push(make_solved_bar(i, tag, t, notes));
        } else {
            acc_out.push(make_solved_bar(i, "canon_rest", 0.10, Vec::new()));
        }

        // Voice 3 (Bass / Comes 2): enters at bar 2 (2-bar delay)
        if i >= 2 {
            let notes = if mirror {
                // Augmentation: stretch earlier subject bar at half speed across 2 bars
                let aug_src = subj_bars.get((i - 2) / 2).cloned().unwrap_or_default();
                let half_window = bar_ticks / 2;
                let part = (i - 2) % 2;
                let window_start = if part == 0 { 0 } else { half_window };
                let aug_notes: Vec<MidiNoteEvent> = aug_src
                    .iter()
                    .filter(|n| n.offset >= window_start && n.offset < window_start + half_window)
                    .map(|n| {
                        let off = (n.offset - window_start) * 2;
                        let dur = (n.duration * 2).min(bar_ticks.saturating_sub(off)).max(PPQN / 2);
                        let (low, high) = VoiceRole::Bass.tessitura();
                        MidiNoteEvent {
                            offset: off,
                            duration: dur,
                            midi: snap_diatonic(&key, n.midi as i32 - 24, low, high),
                            velocity: 78,
                        }
                    })
                    .collect();
                aug_notes
            } else {
                let src = subj_bars.get(i - 2).cloned().unwrap_or_default();
                transpose_notes(&src, -24, &key, VoiceRole::Bass, -2)
            };
            let tag = if mirror { "canon_aug_bass" } else { "canon_comes_bass" };
            bas_out.push(make_solved_bar(i, tag, t, notes));
        } else {
            bas_out.push(make_solved_bar(i, "canon_rest", 0.10, Vec::new()));
        }
    }

    let mut tracks = HashMap::new();
    tracks.insert(VoiceRole::Melody, mel_out);
    tracks.insert(VoiceRole::Accompaniment, acc_out);
    tracks.insert(VoiceRole::Bass, bas_out);

    let comp = SolvedComposition {
        template: tpl.clone(),
        seed: base_comp.seed,
        tracks,
        total_cost: 0.0,
        glue_edits: 0,
    };
    (tpl, comp)
}

/// Builds a 12-bar 3-voice Baroque Fugue (Exposition -> Episode -> Stretto -> Pedal Cadence)
/// using the opening 2 bars of the active section's Melody as the Fugue Subject.
fn build_fugue_3_voice(base_comp: &SolvedComposition) -> (PieceTemplate, SolvedComposition) {
    let key = base_comp.template.key;
    let ts = base_comp.template.time_signature;
    let bar_ticks = ts.bar_ticks();
    let dom_key = key.dominant_key();

    // Extract 2-bar Subject from the base composition's Melody
    let mel_src = base_comp.tracks.get(&VoiceRole::Melody);
    let subj_0 = mel_src.and_then(|v| v.first()).map(|b| b.notes.clone()).unwrap_or_default();
    let subj_1 = mel_src
        .and_then(|v| v.get(1))
        .map(|b| b.notes.clone())
        .unwrap_or_else(|| subj_0.clone());

    let tonic = key.diatonic_triad(0);
    let predom = key.diatonic_triad(3);
    let dom7 = Chord::new(4, ChordQuality::Dominant7);

    let bars = vec![
        // Bars 1-2: Subject alone (Soprano)
        BarSlot::new(tonic, HarmonicFunction::Tonic),
        BarSlot::new(dom7, HarmonicFunction::Dominant),
        // Bars 3-4: Answer at Dominant (Alto) + Countersubject (Soprano)
        BarSlot::new(key.diatonic_triad(4), HarmonicFunction::Dominant),
        BarSlot::new(tonic, HarmonicFunction::Tonic).with_phrase_end(),
        // Bars 5-6: Subject (Bass) + Countersubject (Alto) + Free Counterpoint (Soprano)
        BarSlot::new(tonic, HarmonicFunction::Tonic),
        BarSlot::new(predom, HarmonicFunction::Predominant),
        // Bars 7-8: Episode (sequential development toward Dominant)
        BarSlot::new(key.diatonic_triad(1), HarmonicFunction::Predominant),
        BarSlot::new(dom7, HarmonicFunction::Dominant).with_phrase_end(),
        // Bars 9-10: Stretto (tight overlapping entries at Golden Ratio climax!)
        BarSlot::new(key.diatonic_triad(5), HarmonicFunction::Tonic),
        BarSlot::new(dom7, HarmonicFunction::Dominant),
        // Bars 11-12: Dominant Pedal -> Final 3-voice Tonic Cadence
        BarSlot::new(dom7, HarmonicFunction::Dominant),
        BarSlot::new(tonic, HarmonicFunction::Cadential).with_phrase_end(),
    ];

    let tpl = PieceTemplate {
        title: format!("3-Voice Fugue in {} {:?}", key.tonic, key.mode),
        bpm: base_comp.template.bpm.clamp(84, 132),
        key,
        time_signature: ts,
        bars,
        curve: TensionCurve::GoldenRatio {
            climax_pos: 0.72, // Stretto peaks at bars 9-10
            start: 0.25,
            peak: 0.95,
            end: 0.20,
        },
    };

    let ans_0 = transpose_notes(&subj_0, -5, &dom_key, VoiceRole::Accompaniment, -4);
    let ans_1 = transpose_notes(&subj_1, -5, &dom_key, VoiceRole::Accompaniment, -4);
    let cs_0_sop = make_countersubject(&ans_0, &key, VoiceRole::Melody, bar_ticks);
    let cs_1_sop = make_countersubject(&ans_1, &key, VoiceRole::Melody, bar_ticks);

    let bas_subj_0 = transpose_notes(&subj_0, -24, &key, VoiceRole::Bass, 0);
    let bas_subj_1 = transpose_notes(&subj_1, -24, &key, VoiceRole::Bass, 0);
    let cs_0_alto = make_countersubject(&bas_subj_0, &key, VoiceRole::Accompaniment, bar_ticks);
    let cs_1_alto = make_countersubject(&bas_subj_1, &key, VoiceRole::Accompaniment, bar_ticks);

    // Episode sequence (head motif ascending by step)
    let ep_sop_0 = transpose_notes(&subj_0, 2, &key, VoiceRole::Melody, 2);
    let ep_sop_1 = transpose_notes(&subj_0, 4, &key, VoiceRole::Melody, 4);
    let ep_alt_0 = transpose_notes(&subj_1, -10, &key, VoiceRole::Accompaniment, -2);
    let ep_alt_1 = transpose_notes(&subj_1, -8, &key, VoiceRole::Accompaniment, 0);
    let ep_bas_0 = transpose_notes(&subj_0, -22, &key, VoiceRole::Bass, 0);
    let ep_bas_1 = transpose_notes(&subj_0, -20, &key, VoiceRole::Bass, 2);

    // Stretto (Bar 9: Soprano enters at beat 1, Alto enters 2 beats later!)
    let half_bar = bar_ticks / 2;
    let stretto_alt_bar9: Vec<MidiNoteEvent> = subj_0
        .iter()
        .filter(|n| n.offset < half_bar)
        .map(|n| {
            let off = n.offset + half_bar;
            let dur = n.duration.min(bar_ticks.saturating_sub(off)).max(PPQN / 4);
            let (low, high) = VoiceRole::Accompaniment.tessitura();
            MidiNoteEvent {
                offset: off,
                duration: dur,
                midi: snap_diatonic(&key, n.midi as i32 - 5, low, high),
                velocity: 84,
            }
        })
        .collect();

    // Bar 11 Dominant pedal in Bass
    let dom_root = crate::theory::PitchAnchor::ChordTone { index: 0 }
        .resolve(&key, &dom7, VoiceRole::Bass.base_octave(), 0)
        .unwrap_or(43);
    let dom_pedal = vec![MidiNoteEvent {
        offset: 0,
        duration: bar_ticks.saturating_sub(40).max(PPQN),
        midi: dom_root,
        velocity: 86,
    }];

    let mel_bars = vec![
        make_solved_bar(0, "fugue_subj_1", 0.28, subj_0.clone()),
        make_solved_bar(1, "fugue_subj_2", 0.34, subj_1.clone()),
        make_solved_bar(2, "fugue_cs_1", 0.48, cs_0_sop.clone()),
        make_solved_bar(3, "fugue_cs_2", 0.52, cs_1_sop.clone()),
        make_solved_bar(4, "fugue_free_1", 0.62, transpose_notes(&cs_0_sop, 2, &key, VoiceRole::Melody, 4)),
        make_solved_bar(5, "fugue_free_2", 0.68, transpose_notes(&cs_1_sop, 2, &key, VoiceRole::Melody, 4)),
        make_solved_bar(6, "fugue_ep_1", 0.74, ep_sop_0),
        make_solved_bar(7, "fugue_ep_2", 0.82, ep_sop_1),
        make_solved_bar(8, "fugue_stretto_1", 0.92, transpose_notes(&subj_0, 0, &key, VoiceRole::Melody, 10)),
        make_solved_bar(9, "fugue_stretto_2", 0.96, transpose_notes(&subj_1, 0, &key, VoiceRole::Melody, 12)),
        make_solved_bar(10, "fugue_cad_prep", 0.72, cs_1_sop),
        make_solved_bar(11, "fugue_cadence", 0.18, cadence_note(&key, VoiceRole::Melody, bar_ticks, 0)),
    ];

    let acc_bars = vec![
        make_solved_bar(0, "fugue_rest", 0.10, Vec::new()),
        make_solved_bar(1, "fugue_rest", 0.10, Vec::new()),
        make_solved_bar(2, "fugue_ans_1", 0.48, ans_0.clone()),
        make_solved_bar(3, "fugue_ans_2", 0.52, ans_1.clone()),
        make_solved_bar(4, "fugue_cs_alto1", 0.62, cs_0_alto),
        make_solved_bar(5, "fugue_cs_alto2", 0.68, cs_1_alto),
        make_solved_bar(6, "fugue_ep_alto1", 0.74, ep_alt_0),
        make_solved_bar(7, "fugue_ep_alto2", 0.82, ep_alt_1),
        make_solved_bar(8, "fugue_stretto_a1", 0.92, stretto_alt_bar9),
        make_solved_bar(9, "fugue_stretto_a2", 0.94, ans_1),
        make_solved_bar(10, "fugue_dom_inner", 0.72, ans_0),
        make_solved_bar(11, "fugue_cadence", 0.18, cadence_note(&key, VoiceRole::Accompaniment, bar_ticks, 1)),
    ];

    let bas_bars = vec![
        make_solved_bar(0, "fugue_rest", 0.10, Vec::new()),
        make_solved_bar(1, "fugue_rest", 0.10, Vec::new()),
        make_solved_bar(2, "fugue_rest", 0.10, Vec::new()),
        make_solved_bar(3, "fugue_rest", 0.10, Vec::new()),
        make_solved_bar(4, "fugue_subj_bas1", 0.62, bas_subj_0.clone()),
        make_solved_bar(5, "fugue_subj_bas2", 0.68, bas_subj_1),
        make_solved_bar(6, "fugue_ep_bas1", 0.74, ep_bas_0),
        make_solved_bar(7, "fugue_ep_bas2", 0.82, ep_bas_1),
        make_solved_bar(8, "fugue_stretto_b1", 0.90, transpose_notes(&subj_0, -24, &key, VoiceRole::Bass, 6)),
        make_solved_bar(9, "fugue_stretto_b2", 0.94, bas_subj_0),
        make_solved_bar(10, "fugue_dom_pedal", 0.76, dom_pedal),
        make_solved_bar(11, "fugue_cadence", 0.18, cadence_note(&key, VoiceRole::Bass, bar_ticks, 0)),
    ];

    let mut tracks = HashMap::new();
    tracks.insert(VoiceRole::Melody, mel_bars);
    tracks.insert(VoiceRole::Accompaniment, acc_bars);
    tracks.insert(VoiceRole::Bass, bas_bars);

    let comp = SolvedComposition {
        template: tpl.clone(),
        seed: base_comp.seed,
        tracks,
        total_cost: 0.0,
        glue_edits: 0,
    };
    (tpl, comp)
}
