use crate::arc::{PieceTemplate, TensionCurve};
use crate::fragment::FragmentLibrary;
use crate::realize::MidiNoteEvent;
use crate::solver::{solve, SolvedComposition, SolverConfig, SolverError};
use crate::theory::{Chord, ChordQuality, Key, Mode, VoiceRole, PPQN};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VariationKind {
    /// Decorates the theme's melody with diatonic passing/neighbor 8th & 16th-note ornaments.
    Ornamented,
    /// Flips Major <-> Minor (Beethoven/Schubert Maggiore/Minore variation) preserving thematic DNA.
    ParallelMode,
    /// Boosts rhythmic drive & energy across accompaniment, bass, and melody.
    RhythmicDrive,
    /// Melodically inverts the theme's contour around its opening pitch (Bach-style).
    Inversion,
    /// Adds off-beat syncopated anticipations and lush 7th chord extensions.
    Syncopated,
    /// Slows tempo and thins texture into a tender Adagio / Nocturne variation.
    AdagioSparse,
}

impl VariationKind {
    pub const ALL: &'static [Self] = &[
        Self::Ornamented,
        Self::ParallelMode,
        Self::RhythmicDrive,
        Self::Inversion,
        Self::Syncopated,
        Self::AdagioSparse,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Ornamented => "Ornamented (16ths)",
            Self::ParallelMode => "Parallel Minor/Major",
            Self::RhythmicDrive => "Rhythmic Drive",
            Self::Inversion => "Melodic Inversion",
            Self::Syncopated => "Syncopated & 7ths",
            Self::AdagioSparse => "Adagio / Nocturne",
        }
    }

    pub fn short_tag(self) -> &'static str {
        match self {
            Self::Ornamented => "Ornamented",
            Self::ParallelMode => "Min/Maj",
            Self::RhythmicDrive => "Drive",
            Self::Inversion => "Inverted",
            Self::Syncopated => "Syncopated",
            Self::AdagioSparse => "Adagio",
        }
    }
}

/// Generates a musical variation from an existing solved section (preserving manual Hookpad edits
/// on the theme where appropriate and re-solving supporting voices cleanly).
pub fn create_variation(
    base_comp: &SolvedComposition,
    library: &FragmentLibrary,
    base_config: &SolverConfig,
    kind: VariationKind,
) -> Result<(PieceTemplate, SolvedComposition), SolverError> {
    let mut tpl = base_comp.template.clone();
    let mut cfg = base_config.clone();
    cfg.seed = cfg.seed.wrapping_add(match kind {
        VariationKind::Ornamented => 101,
        VariationKind::ParallelMode => 202,
        VariationKind::RhythmicDrive => 303,
        VariationKind::Inversion => 404,
        VariationKind::Syncopated => 505,
        VariationKind::AdagioSparse => 606,
    });

    match kind {
        VariationKind::Ornamented => {
            let mut comp = base_comp.clone();
            ornament_melody(&mut comp, false);
            comp.template = tpl.clone();
            Ok((tpl, comp))
        }

        VariationKind::ParallelMode => {
            let new_mode = flip_parallel_mode(tpl.key.mode);
            tpl.key = Key::new(tpl.key.tonic, new_mode);
            for slot in &mut tpl.bars {
                if let Some(k) = slot.key_override {
                    slot.key_override = Some(Key::new(k.tonic, flip_parallel_mode(k.mode)));
                }
                if slot.chord.quality != ChordQuality::Dominant7 {
                    let eff = tpl.key;
                    slot.chord = eff.diatonic_triad(slot.chord.root_degree);
                }
            }
            let comp = solve(&tpl, library, &cfg)?;
            Ok((tpl, comp))
        }

        VariationKind::RhythmicDrive => {
            tpl.curve = shift_curve(&tpl.curve, 0.24);
            tpl.bpm = (tpl.bpm + 10).min(180);
            // Unlock Accompaniment & Bass so the solver picks higher-energy driving patterns,
            // while keeping the theme's melody skeleton and ornamenting it.
            for slot in &mut tpl.bars {
                slot.locked.remove(&VoiceRole::Accompaniment);
                slot.locked.remove(&VoiceRole::Bass);
            }
            let mut comp = solve(&tpl, library, &cfg)?;
            if let Some(base_mel) = base_comp.tracks.get(&VoiceRole::Melody) {
                comp.tracks.insert(VoiceRole::Melody, base_mel.clone());
                ornament_melody(&mut comp, true);
            }
            Ok((tpl, comp))
        }

        VariationKind::Inversion => {
            let mut comp = base_comp.clone();
            invert_melody(&mut comp);
            comp.template = tpl.clone();
            Ok((tpl, comp))
        }

        VariationKind::Syncopated => {
            for slot in &mut tpl.bars {
                slot.chord = enrich_seventh(slot.chord);
                slot.locked.remove(&VoiceRole::Accompaniment);
            }
            let mut comp = solve(&tpl, library, &cfg)?;
            if let Some(base_mel) = base_comp.tracks.get(&VoiceRole::Melody) {
                comp.tracks.insert(VoiceRole::Melody, base_mel.clone());
                syncopate_melody(&mut comp);
            }
            Ok((tpl, comp))
        }

        VariationKind::AdagioSparse => {
            tpl.bpm = ((tpl.bpm as f32) * 0.78).round().clamp(52.0, 140.0) as u16;
            tpl.curve = shift_curve(&tpl.curve, -0.26);
            for slot in &mut tpl.bars {
                slot.locked.remove(&VoiceRole::Accompaniment);
                slot.locked.remove(&VoiceRole::Bass);
            }
            let mut comp = solve(&tpl, library, &cfg)?;
            if let Some(base_mel) = base_comp.tracks.get(&VoiceRole::Melody) {
                comp.tracks.insert(VoiceRole::Melody, base_mel.clone());
                thin_melody_adagio(&mut comp);
            }
            Ok((tpl, comp))
        }
    }
}

fn flip_parallel_mode(mode: Mode) -> Mode {
    match mode {
        Mode::Major | Mode::Lydian | Mode::Mixolydian => Mode::HarmonicMinor,
        Mode::NaturalMinor | Mode::HarmonicMinor | Mode::Dorian => Mode::Major,
    }
}

fn shift_curve(curve: &TensionCurve, delta: f32) -> TensionCurve {
    let pts: Vec<(f32, f32)> = (0..=8)
        .map(|i| {
            let p = i as f32 / 8.0;
            let v = (curve.eval(p) + delta).clamp(0.10, 0.98);
            (p, v)
        })
        .collect();
    TensionCurve::Custom { points: pts }
}

fn enrich_seventh(c: Chord) -> Chord {
    let quality = match c.quality {
        ChordQuality::Major => ChordQuality::Major7,
        ChordQuality::Minor => ChordQuality::Minor7,
        ChordQuality::Diminished => ChordQuality::HalfDiminished7,
        other => other,
    };
    Chord { quality, ..c }
}

/// Finds the next diatonic pitch above (`dir > 0`) or below (`dir < 0`) `midi` in `key`.
fn diatonic_neighbor(key: &Key, midi: u8, dir: i32) -> u8 {
    let step = if dir >= 0 { 1 } else { -1 };
    let mut p = midi as i32 + step;
    while (24..=108).contains(&p) {
        if key.is_in_scale(p as u8) {
            return p as u8;
        }
        p += step;
    }
    midi
}

/// Snaps an arbitrary MIDI pitch to the nearest diatonic note in `key`.
fn snap_to_key(key: &Key, midi: i32) -> u8 {
    let clamped = midi.clamp(48, 88);
    if key.is_in_scale(clamped as u8) {
        return clamped as u8;
    }
    if clamped + 1 <= 88 && key.is_in_scale((clamped + 1) as u8) {
        return (clamped + 1) as u8;
    }
    if clamped - 1 >= 48 && key.is_in_scale((clamped - 1) as u8) {
        return (clamped - 1) as u8;
    }
    clamped as u8
}

/// Subdivides longer melody notes with diatonic upper/lower neighbor turns and passing 16ths.
fn ornament_melody(comp: &mut SolvedComposition, dense: bool) {
    let tpl = comp.template.clone();
    let Some(mel_bars) = comp.tracks.get_mut(&VoiceRole::Melody) else {
        return;
    };

    for bar in mel_bars.iter_mut() {
        let key = tpl.effective_key(bar.bar_index);
        let mut new_notes = Vec::with_capacity(bar.notes.len() * 2);

        for (idx, n) in bar.notes.iter().enumerate() {
            let next_midi = bar.notes.get(idx + 1).map(|m| m.midi);
            if n.duration >= PPQN {
                // Split quarter/half note into main note + 16th-note turn or passing bridge
                let tail = PPQN / 4; // 1/16 note
                let main_dur = n.duration - tail * 2;
                let neighbor = diatonic_neighbor(&key, n.midi, if idx % 2 == 0 { 1 } else { -1 });
                let lead = next_midi
                    .and_then(|nm| key.diatonic_passing_tone(n.midi, nm))
                    .unwrap_or_else(|| diatonic_neighbor(&key, n.midi, -1));

                new_notes.push(MidiNoteEvent {
                    offset: n.offset,
                    duration: main_dur.max(PPQN / 4),
                    midi: n.midi,
                    velocity: n.velocity,
                });
                new_notes.push(MidiNoteEvent {
                    offset: n.offset + main_dur.max(PPQN / 4),
                    duration: tail,
                    midi: neighbor,
                    velocity: n.velocity.saturating_sub(6).max(52),
                });
                if n.offset + main_dur.max(PPQN / 4) + tail < n.offset + n.duration {
                    new_notes.push(MidiNoteEvent {
                        offset: n.offset + main_dur.max(PPQN / 4) + tail,
                        duration: tail,
                        midi: lead,
                        velocity: n.velocity.saturating_sub(4).max(54),
                    });
                }
            } else if dense && n.duration >= PPQN / 2 {
                let half = n.duration / 2;
                let neighbor = diatonic_neighbor(&key, n.midi, 1);
                new_notes.push(MidiNoteEvent {
                    offset: n.offset,
                    duration: half,
                    midi: n.midi,
                    velocity: n.velocity,
                });
                new_notes.push(MidiNoteEvent {
                    offset: n.offset + half,
                    duration: n.duration - half,
                    midi: neighbor,
                    velocity: n.velocity.saturating_sub(6).max(52),
                });
            } else {
                new_notes.push(n.clone());
            }
        }
        bar.notes = new_notes;
        bar.actual_tension = (bar.actual_tension + if dense { 0.22 } else { 0.14 }).min(0.98);
    }
}

/// Reflects the melody's pitch contour around its opening note, snapped diatonically into each bar's key.
fn invert_melody(comp: &mut SolvedComposition) {
    let tpl = comp.template.clone();
    let Some(mel_bars) = comp.tracks.get_mut(&VoiceRole::Melody) else {
        return;
    };
    let pivot = mel_bars
        .iter()
        .find_map(|b| b.notes.first().map(|n| n.midi as i32))
        .unwrap_or(72);

    for bar in mel_bars.iter_mut() {
        let key = tpl.effective_key(bar.bar_index);
        for n in &mut bar.notes {
            let reflected = 2 * pivot - n.midi as i32;
            n.midi = snap_to_key(&key, reflected);
        }
    }
}

/// Applies off-beat syncopated anticipations to interior melody notes.
fn syncopate_melody(comp: &mut SolvedComposition) {
    let bar_ticks = comp.template.time_signature.bar_ticks();
    let Some(mel_bars) = comp.tracks.get_mut(&VoiceRole::Melody) else {
        return;
    };
    let shift = PPQN / 4; // 16th-note anticipation

    for bar in mel_bars.iter_mut() {
        for i in 1..bar.notes.len() {
            if bar.notes[i].offset % PPQN == 0 && bar.notes[i].offset >= shift {
                let new_off = bar.notes[i].offset - shift;
                let prev_end = bar.notes[i - 1].offset + bar.notes[i - 1].duration;
                if prev_end > new_off {
                    bar.notes[i - 1].duration =
                        new_off.saturating_sub(bar.notes[i - 1].offset).max(PPQN / 8);
                }
                bar.notes[i].offset = new_off;
                bar.notes[i].duration =
                    (bar.notes[i].duration + shift).min(bar_ticks.saturating_sub(new_off));
            }
        }
    }
}

/// Thins busy runs into a spacious, singing Adagio/Nocturne melody.
fn thin_melody_adagio(comp: &mut SolvedComposition) {
    let bar_ticks = comp.template.time_signature.bar_ticks();
    let Some(mel_bars) = comp.tracks.get_mut(&VoiceRole::Melody) else {
        return;
    };
    for bar in mel_bars.iter_mut() {
        let mut kept: Vec<MidiNoteEvent> = Vec::new();
        for n in &bar.notes {
            // Keep downbeat/strong-beat notes and notes spaced at least a quarter-note apart
            let too_close = kept
                .last()
                .map(|prev| n.offset.saturating_sub(prev.offset) < PPQN)
                .unwrap_or(false);
            if !too_close {
                let mut cloned = n.clone();
                cloned.velocity = cloned.velocity.saturating_sub(12).max(52);
                kept.push(cloned);
            }
        }
        // Legato-stretch each kept note to meet the next note (or barline)
        for i in 0..kept.len() {
            let end = kept
                .get(i + 1)
                .map(|next| next.offset)
                .unwrap_or(bar_ticks.saturating_sub(20));
            kept[i].duration = end.saturating_sub(kept[i].offset).max(PPQN / 2);
        }
        bar.notes = kept;
        bar.actual_tension = (bar.actual_tension - 0.22).max(0.10);
    }
}
