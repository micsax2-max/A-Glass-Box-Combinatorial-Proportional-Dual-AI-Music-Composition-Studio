//! Neural Piano Phrase Generator backed by `wuerfel_piano_10m_q8.mai`
//! (trained on legato stepwise melodies mined from 2,730 Piano-e-Competition performances)
//! with full harmonic awareness of the main AI's chord progression, accompaniment register,
//! clean Beat-1 alignment, and a complete classical articulation & ornament palette:
//! Legato, Staccato, Accent (>), Tie, Grace Note, Turn, Inverted Turn, Trill,
//! Triplet, Quintuplet, Arpeggio, Tremolo, and Glissando — balanced with a tasteful phrase budget.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use micro_ai::MicroAi;
use wuerfel_engine::{
    Chord, Key, MidiNoteEvent, Mode, PieceTemplate, SolvedComposition, TimeSignature, VoiceRole,
    PPQN,
};

use crate::midi_miner::{decode_bar_tokens, encode_bar_tokens, GridNote};

pub fn resolve_piano_model_path(explicit: Option<&str>) -> Result<PathBuf, String> {
    if let Some(p) = explicit {
        let pb = PathBuf::from(p);
        if pb.exists() {
            return Ok(pb);
        }
        return Err(format!("Piano AI model not found: {p}"));
    }
    if let Ok(env_p) = std::env::var("WUERFEL_PIANO_MODEL") {
        let pb = PathBuf::from(&env_p);
        if pb.exists() {
            return Ok(pb);
        }
    }

    let mut candidates = vec![
        PathBuf::from("models/wuerfel_piano_10m_q8.mai"),
        PathBuf::from("models/wuerfel_piano_10m.mai"),
        PathBuf::from("../models/wuerfel_piano_10m_q8.mai"),
        PathBuf::from("../../models/wuerfel_piano_10m_q8.mai"),
    ];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.insert(0, dir.join("models/wuerfel_piano_10m_q8.mai"));
            candidates.insert(1, dir.join("../models/wuerfel_piano_10m_q8.mai"));
            candidates.insert(2, dir.join("../../models/wuerfel_piano_10m_q8.mai"));
        }
    }
    for c in &candidates {
        if c.exists() {
            return Ok(c.clone());
        }
    }
    Err(format!(
        "No piano micro-ai model found (models/wuerfel_piano_10m_q8.mai). Searched: {:?}",
        candidates
    ))
}

/// Controls for the Piano Melody AI generator.
#[derive(Debug, Clone, Copy)]
pub struct PianoGenOptions {
    pub temperature: f32,
    /// `0.0` = pure singing legato cantabile, `0.45` = balanced classical, `1.0` = virtuoso fireworks.
    pub ornament_density: f32,
    /// Shape note velocities with Golden Ratio crescendo/diminuendo & 4-bar phrase swells.
    pub dynamic_phrasing: bool,
}

impl Default for PianoGenOptions {
    fn default() -> Self {
        Self {
            temperature: 0.60,
            ornament_density: 0.45,
            dynamic_phrasing: true,
        }
    }
}

/// Applies musical crescendo / diminuendo dynamic phrasing across Melody, Accompaniment, and Bass
/// following both the macro Golden Ratio tension curve and 4-bar micro phrase swells.
pub fn apply_dynamic_phrasing(comp: &mut SolvedComposition) {
    let n_bars = comp.template.bars.len().max(1);
    for role in [VoiceRole::Melody, VoiceRole::Accompaniment, VoiceRole::Bass] {
        let role_offset: f32 = match role {
            VoiceRole::Melody => 0.0,
            VoiceRole::Accompaniment => -14.0,
            VoiceRole::Bass => -10.0,
        };
        let Some(bars) = comp.tracks.get_mut(&role) else {
            continue;
        };
        for (b_idx, bar) in bars.iter_mut().enumerate() {
            let norm = if n_bars > 1 {
                b_idx as f32 / (n_bars - 1) as f32
            } else {
                0.5
            };
            let macro_t = comp.template.curve.eval(norm); // 0.0..1.0 (peaks at 61.8% Golden Ratio)
            // Micro 4-bar phrase swell: gentle crescendo into bar 3, taper diminuendo on bar 4
            let micro_swell = match b_idx % 4 {
                0 => -4.0,
                1 => 2.0,
                2 => 7.0,
                _ => -6.0,
            };
            let final_taper = if b_idx + 1 == n_bars { -8.0 } else { 0.0 };
            let target_base = 64.0 + macro_t * 44.0 + micro_swell + final_taper + role_offset;

            let bar_ticks = comp.template.time_signature.bar_ticks().max(1) as f32;
            for n in &mut bar.notes {
                // Preserve relative accent/grace/trill contrast around 86
                let local_delta = n.velocity as f32 - 86.0;
                // Gentle intra-bar crescendo/diminuendo slope toward next bar
                let pos_in_bar = (n.offset as f32 / bar_ticks).clamp(0.0, 1.0);
                let intra = if b_idx % 4 == 3 {
                    -6.0 * pos_in_bar // phrase-end diminuendo
                } else if b_idx % 4 == 2 {
                    6.0 * pos_in_bar // surge into phrase peak
                } else {
                    0.0
                };
                n.velocity = (target_base + local_delta * 0.65 + intra).round().clamp(38.0, 122.0) as u8;
            }
        }
    }
}

pub struct WuerfelPianoGenerator {
    ai: MicroAi,
    pub model_name: String,
    pub param_count: usize,
    pub is_quantized: bool,
}

impl WuerfelPianoGenerator {
    pub fn load_default() -> Result<Self, String> {
        let path = resolve_piano_model_path(None)?;
        Self::load_from_path(&path)
    }

    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        let ai = MicroAi::load(path)
            .map_err(|e| format!("Failed to load piano model {}: {e}", path.display()))?;
        let model_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("wuerfel_piano.mai")
            .to_string();
        let param_count = ai.config().param_count();
        let is_quantized = ai.is_quantized();
        Ok(Self {
            ai,
            model_name,
            param_count,
            is_quantized,
        })
    }

    /// Generates a lyrical, harmonically locked, beat-aligned concert-piano melody that writes
    /// *alongside* the main AI's chord progression, accompaniment, and bass, using a balanced
    /// classical articulation & ornament palette controlled by `opts`.
    pub fn generate_melody_bars(
        &self,
        template: &PieceTemplate,
        existing_comp: Option<&SolvedComposition>,
        opts: PianoGenOptions,
    ) -> Vec<Vec<MidiNoteEvent>> {
        let n_bars = template.bars.len();
        let ts = template.time_signature;
        let bar_ticks = ts.bar_ticks();
        let step_ticks = PPQN / 4; // 16th-note = 120 ticks
        let base_temp = opts.temperature.clamp(0.45, 0.95);
        let ornament_density = opts.ornament_density.clamp(0.0, 1.0);

        let mut prev_enc: Option<String> = None;
        let mut recent_pitches: Vec<u8> = Vec::with_capacity(64);
        let mut prev_bar_pitches: HashSet<i8> = HashSet::new();
        let mut prev_leap_dir: i32 = 0;
        let mut prev_run_dir: i32 = 0;
        let max_showpieces: usize = if ornament_density < 0.25 {
            0
        } else if ornament_density < 0.72 {
            1
        } else {
            3
        };
        let mut showpieces_used: usize = 0;
        let mut all_bars = Vec::with_capacity(n_bars);

        for b_idx in 0..n_bars {
            let slot = &template.bars[b_idx];
            let eff_key = template.effective_key(b_idx);
            let chord_pcs = chord_pitch_classes(&eff_key, &slot.chord);
            let mode_tag = match eff_key.mode {
                Mode::NaturalMinor | Mode::HarmonicMinor | Mode::Dorian => "min",
                _ => "maj",
            };
            let norm_pos = if n_bars > 1 {
                b_idx as f32 / (n_bars - 1) as f32
            } else {
                0.5
            };
            let target_t = template.curve.eval(norm_pos);
            let t_bucket = if target_t < 0.38 {
                "low"
            } else if target_t > 0.68 {
                "high"
            } else {
                "mid"
            };

            let acc_ceiling = existing_comp
                .map(|c| bar_support_ceiling(c, b_idx))
                .unwrap_or(60);
            let mel_low = (acc_ceiling as i32 + 2).clamp(62, 72);
            let mel_high = (mel_low + 18).clamp(80, 88);

            let tonic_c5 = 72 + eff_key.tonic.semitone();
            let target_center_midi = if b_idx + 1 == n_bars {
                tonic_c5.clamp(mel_low, mel_high)
            } else {
                (tonic_c5 - 2 + (target_t * 10.0).round() as i32).clamp(mel_low + 2, mel_high - 2)
            };

            let is_phrase_start = b_idx % 4 == 0;
            let prompt = if is_phrase_start || prev_enc.is_none() {
                format!("M:{mode_tag} T:{t_bucket} START")
            } else {
                format!("M:{mode_tag} T:{t_bucket} P:{}", prev_enc.as_ref().unwrap())
            };

            let mut best_gnotes: Vec<GridNote> = Vec::new();
            let mut best_score = f32::INFINITY;
            let prev_rel = recent_pitches.last().map(|&m| m as i32 - tonic_c5);

            for attempt in 0..4 {
                let sample_temp = (base_temp + attempt as f32 * 0.12).min(1.05);
                let raw = self.ai.complete(&prompt, 56, sample_temp);
                let cand = decode_bar_tokens(&raw);
                if cand.is_empty() {
                    continue;
                }
                let score = melodic_quality_score(
                    &cand,
                    prev_rel,
                    &prev_bar_pitches,
                    tonic_c5,
                    &chord_pcs,
                );
                if score < best_score {
                    best_score = score;
                    best_gnotes = cand;
                }
            }

            if best_gnotes.is_empty() {
                let root_off = (chord_pcs[0] - eff_key.tonic.semitone()).rem_euclid(12) as i8;
                let third_off =
                    (chord_pcs[1 % chord_pcs.len()] - eff_key.tonic.semitone()).rem_euclid(12) as i8;
                let fifth_off =
                    (chord_pcs[2 % chord_pcs.len()] - eff_key.tonic.semitone()).rem_euclid(12) as i8;
                best_gnotes = vec![
                    GridNote { step: 0, rel: root_off, dur: 4 },
                    GridNote { step: 4, rel: third_off, dur: 4 },
                    GridNote { step: 8, rel: fifth_off, dur: 4 },
                    GridNote { step: 12, rel: third_off, dur: 4 },
                ];
            }

            let is_phrase_end = slot.phrase_end || (b_idx + 1) % 4 == 0 || b_idx + 1 == n_bars;
            let is_final_bar = b_idx + 1 == n_bars;

            let neural_rels: Vec<i8> = best_gnotes.iter().map(|g| g.rel).collect();
            let rhythm_slots = choose_expressive_rhythm(
                b_idx,
                n_bars,
                ts,
                bar_ticks,
                target_t,
                is_phrase_end,
                is_final_bar,
                &neural_rels,
                ornament_density,
                max_showpieces,
                &mut showpieces_used,
            );

            let events = realize_expressive_bar(
                &rhythm_slots,
                &neural_rels,
                eff_key,
                &chord_pcs,
                ts,
                mel_low,
                mel_high,
                is_phrase_end,
                is_final_bar,
                target_center_midi,
                &mut recent_pitches,
                &mut prev_leap_dir,
                &mut prev_run_dir,
            );

            prev_bar_pitches = best_gnotes.iter().map(|g| g.rel).collect();

            let smoothed_grid: Vec<GridNote> = events
                .iter()
                .map(|e| GridNote {
                    step: ((e.offset / step_ticks) as u8).min(15),
                    rel: (e.midi as i32 - tonic_c5).clamp(-12, 19) as i8,
                    dur: ((e.duration / step_ticks) as u8).clamp(1, 16),
                })
                .collect();
            prev_enc = Some(encode_bar_tokens(&smoothed_grid));
            all_bars.push(events);
        }

        all_bars
    }
}

/// Complete classical articulation & ornament palette.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Articulation {
    Legato,
    /// Crisp detached staccato (~52% sounding duration with slight lift).
    Staccato,
    /// Expressive accent above (`>`, marcato velocity highlight).
    Accent,
    /// Ties cleanly into the next slot (sustained suspension with no re-attack).
    Tie,
    /// Crisp acciaccatura grace note stepping into the principal note.
    GraceNote,
    /// Classical 4-note turn (upper -> principal -> lower -> principal).
    Turn,
    /// Inverted 4-note turn (lower -> principal -> upper -> principal).
    InvertedTurn,
    /// Classical 32nd-note trill alternating principal <-> upper diatonic neighbor (with Nachschlag).
    Trill,
    /// Lyrical 3-in-the-time-of-2 triplet (160 ticks/note on quarter, 320 on half).
    Triplet,
    /// Sparkling Chopin/Debussy 5-in-the-time-of-4 quintuplet flourish (96 ticks/note).
    Quintuplet,
    /// Sweeping chord-tone arpeggio rising through the active bar's harmony.
    Arpeggio,
    /// Dramatic measured 32nd-note tremolo alternating principal <-> chord tone a 3rd/6th away.
    Tremolo,
    /// Sparkling diatonic glissando cascade into the climax (capped tastefully per piece).
    Glissando,
}

#[derive(Clone, Copy)]
struct RhythmSlot {
    offset: u32,
    duration: u32,
    is_run: bool,
    articulation: Articulation,
}

/// Picks clean, on-beat rhythmic phrasing with a **tasteful ornament budget**:
/// ~55–60% of bars stay pure singing legato/cantabile (with subtle Accents, Ties, and Grace Notes),
/// while Turns, Triplets, Dotted-Staccato, Arpeggios, Trills, Quintuplets, Tremolos, and Glissandos
/// appear organically at phrase highlights and the Golden Ratio climax without overcrowding.
#[allow(clippy::too_many_arguments)]
fn choose_expressive_rhythm(
    bar_idx: usize,
    _n_bars: usize,
    ts: TimeSignature,
    bar_ticks: u32,
    target_t: f32,
    is_phrase_end: bool,
    is_final_bar: bool,
    neural_rels: &[i8],
    ornament_density: f32,
    max_showpieces: usize,
    showpieces_used: &mut usize,
) -> Vec<RhythmSlot> {
    let s16 = PPQN / 4; // 120 ticks
    let hash = neural_rels
        .iter()
        .fold(bar_idx as usize * 31 + 7, |acc, &r| {
            acc.wrapping_mul(17).wrapping_add((r as i32 + 24) as usize)
        });
    let allow_ornament = ((hash * 13 + bar_idx * 37) % 100) as f32 / 100.0 < ornament_density;
    let pure_cantabile = ornament_density < 0.12;

    let build = |pattern: &[(u32, u32, bool, Articulation)]| -> Vec<RhythmSlot> {
        let mut out = Vec::new();
        for &(st, d, is_run, articulation) in pattern {
            let off = st * s16;
            if off >= bar_ticks {
                break;
            }
            let dur = (d * s16).min(bar_ticks - off);
            if dur >= s16 {
                out.push(RhythmSlot {
                    offset: off,
                    duration: dur,
                    is_run,
                    articulation,
                });
            }
        }
        out
    };

    use Articulation::{
        Accent as Ac, Arpeggio as Ar, Glissando as Gl, GraceNote as Gr, InvertedTurn as It,
        Legato as L, Quintuplet as Q5, Staccato as S, Tie as Ti, Tremolo as Tm, Trill as T,
        Triplet as T3, Turn as Tu,
    };

    // 1. Final cadential bar: resonant singing resolution (with optional grace note into tonic!)
    if is_final_bar {
        return match (ts.numerator, ts.denominator) {
            (3, 4) | (6, 8) => build(&[(0, 4, false, Gr), (4, 8, false, Ac)]),
            _ => build(&[(0, 4, false, L), (4, 12, false, Ac)]),
        };
    }

    // 2. 4-bar phrase endings (bars 4, 8, 12)
    if is_phrase_end {
        let use_trill = !pure_cantabile
            && ornament_density >= 0.30
            && (bar_idx == 7 || (bar_idx == 11 && (allow_ornament || ornament_density >= 0.70)));
        return match (ts.numerator, ts.denominator) {
            (3, 4) | (6, 8) => {
                if use_trill {
                    build(&[(0, 4, false, T), (4, 6, false, L)])
                } else if pure_cantabile {
                    build(&[(0, 4, false, L), (4, 6, false, L)])
                } else {
                    build(&[(0, 4, false, Gr), (4, 6, false, L)])
                }
            }
            _ => {
                if use_trill {
                    build(&[(0, 6, false, L), (6, 2, false, S), (8, 6, false, T)])
                } else if pure_cantabile {
                    build(&[(0, 6, false, L), (6, 2, false, L), (8, 6, false, L)])
                } else {
                    match hash % 3 {
                        0 => build(&[(0, 4, false, L), (4, 4, false, Tu), (8, 6, false, L)]),
                        1 => build(&[(0, 6, false, Ac), (6, 2, false, L), (8, 6, false, L)]),
                        _ => build(&[(0, 4, false, Gr), (4, 10, false, L)]),
                    }
                }
            }
        };
    }

    // Pure lyrical cantabile mode (ornament_density near 0.0): clean singing lines + ties only!
    if pure_cantabile {
        return if bar_ticks == 12 * s16 {
            match hash % 3 {
                0 => build(&[(0, 8, false, L), (8, 4, false, L)]),
                1 => build(&[(0, 4, false, L), (4, 4, false, Ti), (8, 4, false, L)]),
                _ => build(&[(0, 4, false, L), (4, 4, false, L), (8, 4, false, L)]),
            }
        } else {
            match hash % 4 {
                0 => build(&[(0, 8, false, L), (8, 4, false, L), (12, 4, false, L)]),
                1 => build(&[(0, 6, false, L), (6, 2, false, L), (8, 8, false, L)]),
                2 => build(&[(0, 4, false, L), (4, 4, false, Ti), (8, 4, false, L), (12, 4, false, L)]),
                _ => build(&[(0, 4, false, Ac), (4, 4, false, L), (8, 4, false, L), (12, 4, false, L)]),
            }
        };
    }

    // 3. 3/4 or 6/8 meters (12 sixteenths per bar)
    if bar_ticks == 12 * s16 {
        if target_t >= 0.70 && *showpieces_used < max_showpieces {
            *showpieces_used += 1;
            return match hash % 2 {
                0 => build(&[(0, 4, false, Ac), (4, 4, false, Ar), (8, 4, false, Gl)]),
                _ => build(&[(0, 4, false, Ac), (4, 4, false, Tm), (8, 4, false, L)]),
            };
        }
        if (target_t >= 0.62 || bar_idx % 4 == 2) && (allow_ornament || ornament_density >= 0.55) {
            return match hash % 5 {
                0 => build(&[(0, 4, false, Ac), (4, 4, false, Ar), (8, 4, false, L)]),
                1 => build(&[(0, 3, false, L), (3, 1, false, S), (4, 4, false, Tu), (8, 4, false, L)]),
                2 => build(&[(0, 4, false, Gr), (4, 4, false, T3), (8, 4, false, L)]),
                3 => build(&[(0, 4, false, L), (4, 4, false, Q5), (8, 4, false, Ac)]),
                _ => build(&[(0, 4, false, L), (4, 4, false, It), (8, 4, false, L)]),
            };
        } else if target_t < 0.42 {
            return match hash % 3 {
                0 => build(&[(0, 8, false, L), (8, 4, false, L)]),
                1 => build(&[(0, 4, false, Gr), (4, 4, false, Ti), (8, 4, false, L)]),
                _ => build(&[(0, 6, false, L), (6, 2, false, S), (8, 4, false, L)]),
            };
        } else {
            return match hash % 3 {
                0 => build(&[(0, 4, false, L), (4, 4, false, L), (8, 4, false, L)]),
                1 => build(&[(0, 4, false, L), (4, 2, false, S), (6, 2, false, S), (8, 4, false, L)]),
                _ => build(&[(0, 4, false, L), (4, 4, false, T3), (8, 4, false, L)]),
            };
        }
    }

    // 4. 4/4 (and 5/4 / 7/8 / 2/4) — balanced mix of pure singing lines + expressive ornaments!
    if target_t >= 0.72 && *showpieces_used < max_showpieces {
        *showpieces_used += 1;
        return match hash % 2 {
            0 => build(&[(0, 4, false, Ac), (4, 4, false, Ar), (8, 4, false, Gl), (12, 4, false, Ac)]),
            _ => build(&[(0, 4, false, Ac), (4, 4, false, L), (8, 4, false, Tm), (12, 4, false, Ac)]),
        };
    }

    if (target_t >= 0.62 || bar_idx % 4 == 2) && (allow_ornament || ornament_density >= 0.55) {
        // Pre-climax / high-energy bars: tasteful variety of runs, arpeggios, turns, tuplets, dotted-staccato
        match hash % 7 {
            0 => build(&[
                (0, 4, false, Ac),
                (4, 2, false, S),
                (6, 2, false, S),
                (8, 1, true, L),
                (9, 1, true, L),
                (10, 1, true, L),
                (11, 1, true, L),
                (12, 4, false, Ac),
            ]),
            1 => build(&[(0, 4, false, Ac), (4, 4, false, Ar), (8, 4, false, L), (12, 4, false, L)]),
            2 => build(&[(0, 4, false, L), (4, 4, false, Tu), (8, 4, false, L), (12, 4, false, Ac)]),
            3 => build(&[(0, 4, false, Gr), (4, 4, false, It), (8, 4, false, Q5), (12, 4, false, Ac)]),
            4 => build(&[(0, 3, false, Ac), (3, 1, false, S), (4, 3, false, L), (7, 1, false, S), (8, 4, false, L), (12, 4, false, L)]),
            5 => build(&[(0, 4, false, L), (4, 4, false, T3), (8, 4, false, L), (12, 2, false, S), (14, 2, false, L)]),
            _ => build(&[(0, 4, false, L), (4, 4, false, L), (8, 4, false, T), (12, 4, false, L)]),
        }
    } else if target_t < 0.42 || bar_idx % 4 == 0 {
        // Opening & lyrical bars: mostly pure singing notes, gentle Ties, and Grace Notes (not cluttered!)
        match hash % 5 {
            0 => build(&[(0, 8, false, L), (8, 4, false, L), (12, 4, false, L)]),
            1 => build(&[(0, 4, false, Gr), (4, 4, false, Ti), (8, 4, false, L), (12, 4, false, L)]), // lyrical tied suspension!
            2 => build(&[(0, 6, false, L), (6, 2, false, S), (8, 8, false, L)]),
            3 => build(&[(0, 8, false, Ac), (8, 8, false, T3)]),
            _ => build(&[(0, 8, false, L), (8, 4, false, Ti), (12, 4, false, L)]),
        }
    } else {
        // Mid-tension bars: clean singing quarters & eighths with light accents or a single grace/turn
        match hash % 5 {
            0 => build(&[(0, 4, false, L), (4, 4, false, L), (8, 4, false, L), (12, 4, false, L)]),
            1 => build(&[(0, 4, false, Gr), (4, 2, false, L), (6, 2, false, L), (8, 4, false, L), (12, 4, false, L)]),
            2 => build(&[(0, 6, false, L), (6, 2, false, S), (8, 4, false, Ti), (12, 4, false, L)]),
            3 => build(&[(0, 4, false, Ac), (4, 4, false, L), (8, 2, false, S), (10, 2, false, S), (12, 4, false, L)]),
            _ => build(&[(0, 4, false, L), (4, 2, false, L), (6, 2, false, L), (8, 8, false, L)]),
        }
    }
}

fn chord_pitch_classes(key: &Key, chord: &Chord) -> Vec<i32> {
    let root_semi =
        key.tonic.semitone() + key.scale_degree_to_semitones(chord.root_degree as i8, chord.accidental);
    chord
        .quality
        .intervals()
        .iter()
        .map(|&iv| (root_semi + iv).rem_euclid(12))
        .collect()
}

fn bar_support_ceiling(comp: &SolvedComposition, bar_idx: usize) -> u8 {
    let acc_max = comp
        .tracks
        .get(&VoiceRole::Accompaniment)
        .and_then(|t| t.get(bar_idx))
        .and_then(|b| b.max_midi())
        .unwrap_or(58);
    let bas_max = comp
        .tracks
        .get(&VoiceRole::Bass)
        .and_then(|t| t.get(bar_idx))
        .and_then(|b| b.max_midi())
        .unwrap_or(52);
    acc_max.max(bas_max)
}

fn is_strong_beat(offset: u32, ts: TimeSignature) -> bool {
    if offset == 0 {
        return true;
    }
    match (ts.numerator, ts.denominator) {
        (4, 4) => offset == PPQN * 2,
        (6, 8) => offset == (PPQN * 3) / 2,
        (5, 4) => offset == PPQN * 3,
        (7, 8) => offset == PPQN * 2,
        _ => false,
    }
}

fn melodic_quality_score(
    notes: &[GridNote],
    prev_rel: Option<i32>,
    prev_bar_pitches: &HashSet<i8>,
    tonic_c5: i32,
    chord_pcs: &[i32],
) -> f32 {
    if notes.is_empty() {
        return 100.0;
    }
    let mut penalty = 0.0f32;
    if notes.len() < 3 {
        penalty += 4.5;
    }
    let first_pc = (tonic_c5 + notes[0].rel as i32).rem_euclid(12);
    if !chord_pcs.contains(&first_pc) {
        penalty += 3.0;
    }
    let chord_hits = notes
        .iter()
        .filter(|n| chord_pcs.contains(&(tonic_c5 + n.rel as i32).rem_euclid(12)))
        .count();
    if chord_hits == 0 {
        penalty += 6.0;
    }
    let uniq: HashSet<i8> = notes.iter().map(|n| n.rel).collect();
    if uniq.len() <= 1 {
        penalty += 25.0;
    } else if uniq.len() == 2 {
        penalty += 14.0;
    } else if uniq.len() == 3 && notes.len() >= 5 {
        penalty += 3.0;
    }
    if !prev_bar_pitches.is_empty() && !uniq.is_empty() {
        let overlap = uniq.iter().filter(|p| prev_bar_pitches.contains(p)).count();
        if overlap as f32 / uniq.len() as f32 > 0.75 {
            penalty += 8.0;
        }
    }
    for w in notes.windows(3) {
        if w[0].rel == w[2].rel && w[0].rel != w[1].rel {
            penalty += 3.5;
        }
        if w[0].rel == w[1].rel && w[1].rel == w[2].rel {
            penalty += 6.0;
        }
    }
    if let Some(pr) = prev_rel {
        let join = (notes[0].rel as i32 - pr).abs();
        if join > 5 {
            penalty += (join - 5) as f32 * 2.0;
        }
    }
    for w in notes.windows(2) {
        let iv = (w[1].rel as i32 - w[0].rel as i32).abs();
        if iv > 5 {
            penalty += (iv - 5) as f32 * 2.0;
        } else if iv == 0 {
            penalty += 1.2;
        }
    }
    penalty / notes.len() as f32
}

fn snap_to_chord_tone(chord_pcs: &[i32], midi: i32, low: i32, high: i32) -> u8 {
    let target = midi.clamp(low, high);
    let mut best = target;
    let mut best_dist = i32::MAX;
    for p in low..=high {
        if chord_pcs.contains(&(p.rem_euclid(12))) {
            let d = (p - target).abs();
            if d < best_dist {
                best = p;
                best_dist = d;
            }
        }
    }
    best as u8
}

/// Steps to the next chord tone strictly in `dir` (+1 up, -1 down) within `[low, high]`.
fn next_chord_tone(chord_pcs: &[i32], from_midi: u8, dir: i32, low: i32, high: i32) -> u8 {
    let s = if dir >= 0 { 1 } else { -1 };
    let mut c = from_midi as i32 + s;
    while (low..=high).contains(&c) {
        if chord_pcs.contains(&(c.rem_euclid(12))) {
            return c as u8;
        }
        c += s;
    }
    from_midi
}

fn snap_to_key(key: Key, midi: i32, low: i32, high: i32) -> u8 {
    let clamped = midi.clamp(low, high);
    if key.is_in_scale(clamped as u8) {
        return clamped as u8;
    }
    for delta in [1, -1, 2, -2] {
        let cand = (clamped + delta).clamp(low, high);
        if key.is_in_scale(cand as u8) {
            return cand as u8;
        }
    }
    clamped as u8
}

fn diatonic_step(key: Key, from_midi: u8, dir: i32, steps: usize, low: i32, high: i32) -> u8 {
    let mut cur = from_midi as i32;
    let mut moved = 0;
    let s = if dir >= 0 { 1 } else { -1 };
    while moved < steps && cur + s >= low && cur + s <= high {
        cur += s;
        if key.is_in_scale(cur as u8) {
            moved += 1;
        }
    }
    cur.clamp(low, high) as u8
}

#[allow(clippy::too_many_arguments)]
fn realize_expressive_bar(
    rhythm_slots: &[RhythmSlot],
    neural_rels: &[i8],
    key: Key,
    chord_pcs: &[i32],
    ts: TimeSignature,
    low: i32,
    high: i32,
    is_phrase_end: bool,
    is_final_bar: bool,
    target_center_midi: i32,
    recent_pitches: &mut Vec<u8>,
    prev_leap_dir: &mut i32,
    prev_run_dir: &mut i32,
) -> Vec<MidiNoteEvent> {
    let tonic_c5 = 72 + key.tonic.semitone();
    let n = rhythm_slots.len();
    let mut events: Vec<MidiNoteEvent> = Vec::with_capacity(n * 2);

    let run_dir = if let Some(&pm) = recent_pitches.last() {
        if target_center_midi >= pm as i32 {
            1
        } else {
            -1
        }
    } else {
        1
    };

    let mut tie_active = false;

    for (idx, &slot) in rhythm_slots.iter().enumerate() {
        // If the previous slot was marked `Tie`, extend that previous note cleanly across this slot!
        if tie_active {
            tie_active = false;
            if let Some(prev_ev) = events.last_mut() {
                prev_ev.duration += slot.duration;
                continue;
            }
        }

        let is_last_note = idx + 1 == n;
        let anchor_to_chord = is_strong_beat(slot.offset, ts)
            || slot.duration >= PPQN
            || (is_phrase_end && is_last_note);

        let rel = if !neural_rels.is_empty() {
            let src_i = (idx * neural_rels.len()) / n.max(1);
            neural_rels[src_i.min(neural_rels.len() - 1)]
        } else {
            0
        };
        let raw_target = tonic_c5 + rel as i32;

        let midi = if let Some(&pm) = recent_pitches.last() {
            if slot.is_run {
                *prev_run_dir = run_dir;
                *prev_leap_dir = 0;
                diatonic_step(key, pm, run_dir, 1, low, high)
            } else if *prev_run_dir != 0 {
                let dir = *prev_run_dir;
                *prev_run_dir = 0;
                *prev_leap_dir = 0;
                let mut landed = None;
                let mut c = pm as i32 + dir;
                while (c - pm as i32).abs() <= 4 && (low..=high).contains(&c) {
                    if chord_pcs.contains(&(c.rem_euclid(12))) {
                        landed = Some(c as u8);
                        break;
                    }
                    c += dir;
                }
                landed.unwrap_or_else(|| diatonic_step(key, pm, dir, 1, low, high))
            } else {
                let mut best = raw_target;
                let mut best_dist = i32::MAX;
                for oct in [-24, -12, 0, 12, 24] {
                    let c = raw_target + oct;
                    if (low..=high).contains(&c) {
                        let d = (c - pm as i32).abs();
                        if d < best_dist {
                            best = c;
                            best_dist = d;
                        }
                    }
                }
                if best_dist == i32::MAX {
                    best = raw_target.clamp(low, high);
                }

                let mut chosen = if is_final_bar && is_last_note {
                    let tonic_pc = [key.tonic.semitone().rem_euclid(12)];
                    snap_to_chord_tone(&tonic_pc, pm as i32, low, high)
                } else if anchor_to_chord {
                    snap_to_chord_tone(chord_pcs, best, low, high)
                } else {
                    snap_to_key(key, best, low, high)
                };

                let diff = chosen as i32 - pm as i32;

                if *prev_leap_dir != 0 && diff.signum() == *prev_leap_dir && diff.abs() > 2 {
                    let step_back = diatonic_step(key, pm, -*prev_leap_dir, 1, low, high);
                    chosen = if anchor_to_chord {
                        snap_to_chord_tone(chord_pcs, step_back as i32, low, high)
                    } else {
                        step_back
                    };
                } else if diff.abs() > 7 {
                    let stepped = diatonic_step(key, pm, diff.signum(), 2, low, high);
                    chosen = if anchor_to_chord {
                        snap_to_chord_tone(chord_pcs, stepped as i32, low, high)
                    } else {
                        stepped
                    };
                }

                let len = recent_pitches.len();
                let is_ping_pong = len >= 3
                    && recent_pitches[len - 1] == recent_pitches[len - 3]
                    && chosen == recent_pitches[len - 2];
                let is_triple_repeat = len >= 2
                    && recent_pitches[len - 1] == recent_pitches[len - 2]
                    && chosen == pm;
                let is_stale_two_note = len >= 4 && {
                    let tail: HashSet<u8> = recent_pitches[len - 4..].iter().copied().collect();
                    tail.len() <= 2 && tail.contains(&chosen)
                };

                if (is_ping_pong || is_triple_repeat || is_stale_two_note)
                    && !(is_final_bar && is_last_note)
                {
                    let pull_dir = if target_center_midi > pm as i32 {
                        1
                    } else if target_center_midi < pm as i32 {
                        -1
                    } else if pm as i32 > (low + high) / 2 {
                        -1
                    } else {
                        1
                    };
                    if anchor_to_chord {
                        chosen = next_chord_tone(chord_pcs, pm, pull_dir, low, high);
                    } else {
                        let alt1 = diatonic_step(key, pm, pull_dir, 1, low, high);
                        let alt2 = diatonic_step(key, pm, pull_dir, 2, low, high);
                        chosen = if len >= 2 && alt1 == recent_pitches[len - 2] {
                            alt2
                        } else {
                            alt1
                        };
                    }
                }

                let final_diff = chosen as i32 - pm as i32;
                *prev_leap_dir = if final_diff.abs() >= 5 {
                    final_diff.signum()
                } else {
                    0
                };
                chosen
            }
        } else {
            snap_to_chord_tone(chord_pcs, raw_target.clamp(low, high), low, high)
        };

        recent_pitches.push(midi);
        let base_vel = if slot.offset == 0 {
            94
        } else if slot.is_run {
            80
        } else if slot.duration >= PPQN * 2 {
            90
        } else {
            85
        };

        match slot.articulation {
            Articulation::Accent => {
                // Expressive Accent Above (`>`, marcato highlight)
                events.push(MidiNoteEvent {
                    offset: slot.offset,
                    duration: slot.duration,
                    midi,
                    velocity: 114,
                });
            }

            Articulation::Tie => {
                events.push(MidiNoteEvent {
                    offset: slot.offset,
                    duration: slot.duration,
                    midi,
                    velocity: base_vel,
                });
                if !is_last_note {
                    tie_active = true;
                }
            }

            Articulation::GraceNote if slot.duration >= PPQN / 2 => {
                // Crisp acciaccatura grace note (60 ticks) stepping from diatonic neighbor into principal!
                let g_dur = PPQN / 8; // 60 ticks (32nd)
                let g_dir = if run_dir >= 0 { -1 } else { 1 };
                let grace_pitch = diatonic_step(key, midi, g_dir, 1, low, high);
                events.push(MidiNoteEvent {
                    offset: slot.offset,
                    duration: g_dur,
                    midi: grace_pitch,
                    velocity: 74,
                });
                events.push(MidiNoteEvent {
                    offset: slot.offset + g_dur,
                    duration: slot.duration - g_dur,
                    midi,
                    velocity: (base_vel + 8).min(110),
                });
            }

            Articulation::Turn if slot.duration >= PPQN => {
                // Classic 4-note Turn (gruppetto): upper -> principal -> lower -> principal
                let upper = diatonic_step(key, midi, 1, 1, low, high);
                let lower = diatonic_step(key, midi, -1, 1, low, high);
                let step = slot.duration / 4;
                for (k, &p) in [upper, midi, lower, midi].iter().enumerate() {
                    let dur = if k == 3 { slot.duration - step * 3 } else { step };
                    events.push(MidiNoteEvent {
                        offset: slot.offset + k as u32 * step,
                        duration: dur,
                        midi: p,
                        velocity: if k == 0 { 86 } else { 80 },
                    });
                }
            }

            Articulation::InvertedTurn if slot.duration >= PPQN => {
                // Inverted 4-note Turn: lower -> principal -> upper -> principal
                let upper = diatonic_step(key, midi, 1, 1, low, high);
                let lower = diatonic_step(key, midi, -1, 1, low, high);
                let step = slot.duration / 4;
                for (k, &p) in [lower, midi, upper, midi].iter().enumerate() {
                    let dur = if k == 3 { slot.duration - step * 3 } else { step };
                    events.push(MidiNoteEvent {
                        offset: slot.offset + k as u32 * step,
                        duration: dur,
                        midi: p,
                        velocity: if k == 0 { 86 } else { 80 },
                    });
                }
            }

            Articulation::Trill if slot.duration >= PPQN => {
                let step32 = PPQN / 8; // 60 ticks
                let count = (slot.duration / step32).max(4);
                let upper = diatonic_step(key, midi, 1, 1, low, high);
                let lower = diatonic_step(key, midi, -1, 1, low, high);
                for k in 0..count {
                    let pitch = if count >= 6 && k == count - 2 {
                        lower
                    } else if count >= 6 && k == count - 1 {
                        midi
                    } else if k % 2 == 0 {
                        midi
                    } else {
                        upper
                    };
                    events.push(MidiNoteEvent {
                        offset: slot.offset + k * step32,
                        duration: step32,
                        midi: pitch,
                        velocity: if k % 2 == 0 { 84 } else { 76 },
                    });
                }
            }

            Articulation::Triplet if slot.duration >= PPQN => {
                let step_t = slot.duration / 3;
                let p0 = midi;
                let p1 = diatonic_step(key, p0, run_dir, 1, low, high);
                let p2 = diatonic_step(key, p1, run_dir, 1, low, high);
                for (k, &p) in [p0, p1, p2].iter().enumerate() {
                    let dur = if k == 2 { slot.duration - step_t * 2 } else { step_t };
                    events.push(MidiNoteEvent {
                        offset: slot.offset + k as u32 * step_t,
                        duration: dur,
                        midi: p,
                        velocity: if k == 0 { 88 } else { 80 },
                    });
                }
                recent_pitches.push(p1);
                recent_pitches.push(p2);
                *prev_run_dir = run_dir;
            }

            Articulation::Quintuplet if slot.duration >= PPQN => {
                let step_q = slot.duration / 5;
                let mut cur = midi;
                for k in 0..5u32 {
                    let dur = if k == 4 { slot.duration - step_q * 4 } else { step_q };
                    events.push(MidiNoteEvent {
                        offset: slot.offset + k * step_q,
                        duration: dur,
                        midi: cur,
                        velocity: if k == 0 { 86 } else { 78 },
                    });
                    if k < 4 {
                        cur = diatonic_step(key, cur, run_dir, 1, low, high);
                        recent_pitches.push(cur);
                    }
                }
                *prev_run_dir = run_dir;
            }

            Articulation::Arpeggio if slot.duration >= PPQN => {
                // Sweeping 4-note chord-tone arpeggio in `run_dir` through the active bar's harmony!
                let step_a = slot.duration / 4;
                let mut cur = snap_to_chord_tone(chord_pcs, midi as i32, low, high);
                for k in 0..4u32 {
                    let dur = if k == 3 { slot.duration - step_a * 3 } else { step_a };
                    events.push(MidiNoteEvent {
                        offset: slot.offset + k * step_a,
                        duration: dur,
                        midi: cur,
                        velocity: 82 + (k as u8 * 4),
                    });
                    if k < 3 {
                        cur = next_chord_tone(chord_pcs, cur, run_dir, low, high);
                        recent_pitches.push(cur);
                    }
                }
                *prev_run_dir = run_dir;
            }

            Articulation::Tremolo if slot.duration >= PPQN => {
                // Dramatic measured 32nd-note tremolo alternating principal <-> chord tone above/below!
                let step32 = PPQN / 8; // 60 ticks
                let count = (slot.duration / step32).max(4);
                let partner = next_chord_tone(chord_pcs, midi, run_dir, low, high);
                let partner = if partner == midi {
                    next_chord_tone(chord_pcs, midi, -run_dir, low, high)
                } else {
                    partner
                };
                for k in 0..count {
                    let pitch = if k % 2 == 0 { midi } else { partner };
                    events.push(MidiNoteEvent {
                        offset: slot.offset + k * step32,
                        duration: step32,
                        midi: pitch,
                        velocity: if k % 2 == 0 { 96 } else { 84 },
                    });
                }
            }

            Articulation::Glissando if slot.duration >= PPQN => {
                // Sparkling diatonic glissando cascade (8 rapid 32nd-note steps across an octave!)
                let step_g = (slot.duration / 8).max(30);
                let mut cur = midi;
                for k in 0..8u32 {
                    let off = slot.offset + k * step_g;
                    if off >= slot.offset + slot.duration {
                        break;
                    }
                    let dur = if k == 7 {
                        (slot.offset + slot.duration).saturating_sub(off)
                    } else {
                        step_g
                    };
                    events.push(MidiNoteEvent {
                        offset: off,
                        duration: dur.max(30),
                        midi: cur,
                        velocity: 74 + (k as u8 * 4).min(36),
                    });
                    if k < 7 {
                        cur = diatonic_step(key, cur, run_dir, 1, low, high);
                        recent_pitches.push(cur);
                    }
                }
                *prev_run_dir = run_dir;
            }

            Articulation::Staccato => {
                let stac_dur = ((slot.duration as f32 * 0.52).round() as u32)
                    .clamp(PPQN / 8, slot.duration);
                events.push(MidiNoteEvent {
                    offset: slot.offset,
                    duration: stac_dur,
                    midi,
                    velocity: 90,
                });
            }

            _ => {
                events.push(MidiNoteEvent {
                    offset: slot.offset,
                    duration: slot.duration,
                    midi,
                    velocity: base_vel,
                });
            }
        }
    }

    events
}
