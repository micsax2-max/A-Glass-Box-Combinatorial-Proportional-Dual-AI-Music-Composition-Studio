use midly::num::{u15, u24, u28, u4, u7};
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, Track, TrackEvent, TrackEventKind};
use std::path::Path;
use thiserror::Error;
use wuerfel_engine::{SolvedComposition, Tick, VoiceRole, PPQN};

#[derive(Debug, Error)]
pub enum MidiError {
    #[error("failed to write MIDI file: {0}")]
    Io(#[from] std::io::Error),
}

/// General MIDI program numbers for the three default voice layers.
#[derive(Debug, Clone, Copy)]
pub struct GmInstrumentMap {
    pub melody: u8,        // 0 = Acoustic Grand Piano (or 40 = Violin, 73 = Flute)
    pub accompaniment: u8, // 0 = Acoustic Grand Piano (or 48 = String Ensemble)
    pub bass: u8,          // 0 = Acoustic Grand Piano (or 42 = Cello)
}

impl GmInstrumentMap {
    pub fn for_style(style: wuerfel_engine::StylePack) -> Self {
        let (melody, accompaniment, bass) = style.default_gm_programs();
        Self {
            melody,
            accompaniment,
            bass,
        }
    }

    pub fn from_tuple((melody, accompaniment, bass): (u8, u8, u8)) -> Self {
        Self {
            melody,
            accompaniment,
            bass,
        }
    }
}

impl Default for GmInstrumentMap {
    fn default() -> Self {
        Self {
            melody: 0,
            accompaniment: 0,
            bass: 0,
        }
    }
}

/// Expressive MIDI performance controls applied during export.
#[derive(Debug, Clone, Copy)]
pub struct MidiExpression {
    /// Emit pianist Sustain Pedal (MIDI CC64) changes cleanly on every harmonic bar boundary.
    pub sustain_pedal: bool,
    /// Subtle expressive rubato tempo breathing (`0.0` = strict metronome, `1.0` = romantic rubato).
    pub rubato: f32,
}

impl Default for MidiExpression {
    fn default() -> Self {
        Self {
            sustain_pedal: false,
            rubato: 0.0,
        }
    }
}

/// Encodes a single solved composition into Standard MIDI File (Format 1) bytes.
pub fn to_midi_bytes(
    comp: &SolvedComposition,
    instruments: GmInstrumentMap,
) -> Result<Vec<u8>, MidiError> {
    work_to_midi_bytes_with_expression(&[(comp, instruments)], MidiExpression::default())
}

/// Encodes a single solved composition with optional Sustain Pedal (CC64) and Rubato tempo curve.
pub fn to_midi_bytes_with_expression(
    comp: &SolvedComposition,
    instruments: GmInstrumentMap,
    expr: MidiExpression,
) -> Result<Vec<u8>, MidiError> {
    work_to_midi_bytes_with_expression(&[(comp, instruments)], expr)
}

/// Encodes a multi-section work (Section A -> Section B -> Section C -> ...) into a single
/// Standard MIDI File (Format 1), preserving each section's BPM, time signature, and instruments.
pub fn work_to_midi_bytes(
    sections: &[(&SolvedComposition, GmInstrumentMap)],
) -> Result<Vec<u8>, MidiError> {
    work_to_midi_bytes_with_expression(sections, MidiExpression::default())
}

/// Encodes a multi-section work with optional Sustain Pedal (CC64) and expressive Rubato tempo breathing.
pub fn work_to_midi_bytes_with_expression(
    sections: &[(&SolvedComposition, GmInstrumentMap)],
    expr: MidiExpression,
) -> Result<Vec<u8>, MidiError> {
    let header = Header::new(Format::Parallel, Timing::Metrical(u15::new(PPQN as u16)));
    let mut smf = Smf::new(header);

    // Track 0: Tempo (with optional rubato curve) & Time Signature meta track across all sections
    let mut meta_track: Track = Vec::new();
    let mut meta_last_tick: Tick = 0;
    let mut section_start_ticks: Vec<Tick> = Vec::with_capacity(sections.len());
    let mut cursor_tick: Tick = 0;
    let rubato = expr.rubato.clamp(0.0, 1.0);

    for (comp, _) in sections {
        section_start_ticks.push(cursor_tick);
        let delta = cursor_tick.saturating_sub(meta_last_tick);
        meta_last_tick = cursor_tick;

        let base_bpm = comp.template.bpm.max(20) as f32;
        let us_per_quarter = (60_000_000.0 / base_bpm).round() as u32;
        meta_track.push(TrackEvent {
            delta: u28::new(delta),
            kind: TrackEventKind::Meta(MetaMessage::Tempo(u24::new(us_per_quarter))),
        });

        let denom_pow = (comp.template.time_signature.denominator as f32)
            .log2()
            .round() as u8;
        meta_track.push(TrackEvent {
            delta: u28::new(0),
            kind: TrackEventKind::Meta(MetaMessage::TimeSignature(
                comp.template.time_signature.numerator,
                denom_pow,
                24,
                8,
            )),
        });

        let bar_ticks = comp.template.time_signature.bar_ticks();
        let n_bars = comp.template.bars.len();

        // Emit expressive per-bar rubato tempo breathing (accelerando into climax, ritardando at cadences)
        if rubato > 0.01 && n_bars >= 4 {
            for b in 0..n_bars {
                let norm = b as f32 / (n_bars - 1).max(1) as f32;
                let tension = comp.template.curve.eval(norm);
                let is_phrase_end = (b + 1) % 4 == 0;
                let is_penultimate = b + 2 == n_bars;
                let is_final = b + 1 == n_bars;

                let mult = if is_final {
                    1.0 - 0.18 * rubato // expressive final ritardando
                } else if is_penultimate {
                    1.0 - 0.09 * rubato
                } else if is_phrase_end {
                    1.0 - 0.08 * rubato // gentle phrase-end breath
                } else if tension >= 0.65 {
                    1.0 + 0.05 * rubato // forward surge toward Golden Ratio climax
                } else if b % 4 == 0 {
                    1.0 - 0.02 * rubato // poised phrase opening
                } else {
                    1.0 + 0.02 * rubato * (tension - 0.4)
                };

                let eff_bpm = (base_bpm * mult).clamp(24.0, 260.0);
                let us = (60_000_000.0 / eff_bpm).round() as u32;
                let tick = cursor_tick + b as Tick * bar_ticks;
                if tick > meta_last_tick {
                    let d = tick - meta_last_tick;
                    meta_last_tick = tick;
                    meta_track.push(TrackEvent {
                        delta: u28::new(d),
                        kind: TrackEventKind::Meta(MetaMessage::Tempo(u24::new(us))),
                    });
                }
            }
        }

        cursor_tick = cursor_tick.saturating_add(n_bars as Tick * bar_ticks);
    }

    meta_track.push(TrackEvent {
        delta: u28::new(0),
        kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
    });
    smf.tracks.push(meta_track);

    let roles = [VoiceRole::Melody, VoiceRole::Accompaniment, VoiceRole::Bass];

    for role in roles {
        let channel = u4::new(role.midi_channel());
        // Order: 0 = ProgramChange, 1 = NoteOff, 2 = NoteOn
        let mut raw_events: Vec<(Tick, u8, MidiMessage)> = Vec::new();
        let mut last_program: Option<u8> = None;

        for (sec_idx, (comp, instruments)) in sections.iter().enumerate() {
            let sec_start = section_start_ticks[sec_idx];
            let program = match role {
                VoiceRole::Melody => instruments.melody,
                VoiceRole::Accompaniment => instruments.accompaniment,
                VoiceRole::Bass => instruments.bass,
            };
            if last_program != Some(program) {
                raw_events.push((
                    sec_start,
                    0,
                    MidiMessage::ProgramChange {
                        program: u7::new(program.min(127)),
                    },
                ));
                last_program = Some(program);
            }

            let Some(bars) = comp.tracks.get(&role) else {
                continue;
            };
            let bar_ticks = comp.template.time_signature.bar_ticks();
            for bar in bars {
                let bar_start = sec_start + bar.bar_index as Tick * bar_ticks;

                // Pianist harmonic Sustain Pedal (CC64) on Melody & Accompaniment:
                // press cleanly right after beat 1, lift just before the next chord change!
                if expr.sustain_pedal && matches!(role, VoiceRole::Melody | VoiceRole::Accompaniment) {
                    let ped_on = bar_start + 30;
                    let ped_off = bar_start + bar_ticks.saturating_sub(30);
                    raw_events.push((
                        ped_on,
                        1,
                        MidiMessage::Controller {
                            controller: u7::new(64),
                            value: u7::new(127),
                        },
                    ));
                    raw_events.push((
                        ped_off,
                        1,
                        MidiMessage::Controller {
                            controller: u7::new(64),
                            value: u7::new(0),
                        },
                    ));
                }

                for n in &bar.notes {
                    let start = bar_start + n.offset;
                    let end = start + n.duration;
                    raw_events.push((
                        start,
                        2,
                        MidiMessage::NoteOn {
                            key: u7::new(n.midi.min(127)),
                            vel: u7::new(n.velocity.clamp(1, 127)),
                        },
                    ));
                    raw_events.push((
                        end,
                        1,
                        MidiMessage::NoteOff {
                            key: u7::new(n.midi.min(127)),
                            vel: u7::new(0),
                        },
                    ));
                }
            }
        }

        raw_events.sort_by_key(|(tick, order, _)| (*tick, *order));

        let mut track: Track = Vec::with_capacity(raw_events.len() + 1);
        let mut last_tick: Tick = 0;
        for (tick, _, message) in raw_events {
            let delta = tick.saturating_sub(last_tick);
            last_tick = tick;
            track.push(TrackEvent {
                delta: u28::new(delta),
                kind: TrackEventKind::Midi { channel, message },
            });
        }

        track.push(TrackEvent {
            delta: u28::new(0),
            kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
        });
        smf.tracks.push(track);
    }

    let mut buf = Vec::new();
    smf.write_std(&mut buf)?;
    Ok(buf)
}

/// Writes a solved composition to a `.mid` file on disk.
pub fn write_midi_file(
    comp: &SolvedComposition,
    path: &Path,
    instruments: GmInstrumentMap,
) -> Result<(), MidiError> {
    let bytes = to_midi_bytes(comp, instruments)?;
    std::fs::write(path, bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use wuerfel_engine::{
        solve, FragmentLibrary, Key, Mode, PieceTemplate, PitchClass, SolverConfig, StylePack,
        TimeSignature,
    };

    #[test]
    fn multi_section_work_exports_valid_midi() {
        let lib_a = FragmentLibrary::for_style(StylePack::Classical);
        let tpl_a = PieceTemplate::classical_8_bar(Key::new(PitchClass::C, Mode::Major));
        let sec_a = solve(&tpl_a, &lib_a, &SolverConfig::default()).unwrap();

        let lib_b = FragmentLibrary::for_style(StylePack::Romantic);
        let mut tpl_b = PieceTemplate::romantic_16_bar(Key::new(PitchClass::G, Mode::Major));
        tpl_b.time_signature = TimeSignature::THREE_FOUR;
        let sec_b = solve(&tpl_b, &lib_b, &SolverConfig::default()).unwrap();

        let bytes = work_to_midi_bytes(&[
            (&sec_a, GmInstrumentMap::for_style(StylePack::Classical)),
            (&sec_b, GmInstrumentMap::for_style(StylePack::Romantic)),
        ])
        .expect("multi-section MIDI should encode");

        let parsed = midly::Smf::parse(&bytes).expect("exported multi-section MIDI must parse");
        assert_eq!(parsed.tracks.len(), 4); // Meta + Melody + Accomp + Bass
    }
}
