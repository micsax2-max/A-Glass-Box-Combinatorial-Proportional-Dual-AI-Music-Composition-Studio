//! Fast parallel Rust MIDI corpus miner for Piano-e-Competition (2,730 Disklavier performances).
//!
//! Produces two outputs from a directory of `.mid`/`.MID` files:
//! 1. A curated, deduplicated `FragmentLibrary` JSON (`library/maestro.json`) for Wuerfel's
//!    `StylePack::Maestro` combinatorial solver (Melody, Accompaniment, Bass across Tonic/Predominant/Dominant).
//! 2. A symbolic bar-to-bar piano phrase dataset (`piano_train.tsv` + `piano_val.tsv`) for training
//!    the 10M `micro-ai` neural piano phrase generator (`wuerfel_piano_10m_q8.mai`).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};
use rayon::prelude::*;
use wuerfel_engine::{
    Fragment, FragmentLibrary, HarmonicFunction, PitchAnchor, RelativeNote, TensionMetrics,
    VoiceRole, PPQN,
};

#[derive(Clone, Debug)]
struct RawNote {
    start_sec: f64,
    dur_sec: f64,
    midi: u8,
    _vel: u8,
}

/// Krumhansl-Schmuckler major & minor pitch-class key profiles.
const KS_MAJOR: [f64; 12] = [
    6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
];
const KS_MINOR: [f64; 12] = [
    6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
];

fn pearson_corr(a: &[f64; 12], b: &[f64; 12]) -> f64 {
    let mean_a = a.iter().sum::<f64>() / 12.0;
    let mean_b = b.iter().sum::<f64>() / 12.0;
    let mut num = 0.0;
    let mut da = 0.0;
    let mut db = 0.0;
    for i in 0..12 {
        let xa = a[i] - mean_a;
        let xb = b[i] - mean_b;
        num += xa * xb;
        da += xa * xa;
        db += xb * xb;
    }
    if da <= 1e-12 || db <= 1e-12 {
        0.0
    } else {
        num / (da * db).sqrt()
    }
}

/// Detects `(tonic_pc 0..12, is_minor)` via Krumhansl-Schmuckler duration-weighted histogram.
fn detect_key(notes: &[RawNote]) -> (i32, bool) {
    let mut hist = [0.0f64; 12];
    for n in notes {
        hist[(n.midi % 12) as usize] += n.dur_sec.clamp(0.05, 2.0);
    }
    let mut best_score = f64::NEG_INFINITY;
    let mut best_tonic = 0i32;
    let mut best_minor = false;

    for tonic in 0..12 {
        let mut rotated = [0.0f64; 12];
        for i in 0..12 {
            rotated[i] = hist[(tonic + i) % 12];
        }
        let s_maj = pearson_corr(&rotated, &KS_MAJOR);
        if s_maj > best_score {
            best_score = s_maj;
            best_tonic = tonic as i32;
            best_minor = false;
        }
        let s_min = pearson_corr(&rotated, &KS_MINOR);
        if s_min > best_score {
            best_score = s_min;
            best_tonic = tonic as i32;
            best_minor = true;
        }
    }
    (best_tonic, best_minor)
}

/// Parses a MIDI file into absolute-second `RawNote`s plus an estimated beat duration (seconds).
fn parse_midi_notes(path: &Path) -> Option<(Vec<RawNote>, f64)> {
    let data = fs::read(path).ok()?;
    let smf = Smf::parse(&data).ok()?;
    let ppqn = match smf.header.timing {
        Timing::Metrical(t) => t.as_int() as f64,
        Timing::Timecode(fps, sub) => (fps.as_f32() as f64) * (sub as f64),
    };
    if ppqn <= 0.0 {
        return None;
    }

    // Collect tempo map (tick -> us_per_quarter) across all tracks.
    let mut tempos: Vec<(u64, u32)> = vec![(0, 500_000)]; // default 120 BPM
    for track in &smf.tracks {
        let mut tick = 0u64;
        for ev in track {
            tick += ev.delta.as_int() as u64;
            if let TrackEventKind::Meta(MetaMessage::Tempo(t)) = ev.kind {
                let us = t.as_int().clamp(200_000, 1_500_000);
                tempos.push((tick, us));
            }
        }
    }
    tempos.sort_by_key(|&(t, _)| t);
    tempos.dedup_by_key(|t| t.0);

    let tick_to_sec = |target_tick: u64| -> f64 {
        let mut sec = 0.0;
        let mut prev_tick = 0u64;
        let mut cur_us = 500_000u32;
        for &(t, us) in &tempos {
            if t >= target_tick {
                break;
            }
            if t > prev_tick {
                sec += ((t - prev_tick) as f64 / ppqn) * (cur_us as f64 / 1_000_000.0);
                prev_tick = t;
            }
            cur_us = us;
        }
        if target_tick > prev_tick {
            sec += ((target_tick - prev_tick) as f64 / ppqn) * (cur_us as f64 / 1_000_000.0);
        }
        sec
    };

    let mut notes = Vec::with_capacity(2048);
    for track in &smf.tracks {
        let mut tick = 0u64;
        let mut active: HashMap<u8, (f64, u8)> = HashMap::new();
        for ev in track {
            tick += ev.delta.as_int() as u64;
            if let TrackEventKind::Midi { message, .. } = ev.kind {
                match message {
                    MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                        let k = key.as_int();
                        let s = tick_to_sec(tick);
                        if let Some((prev_s, prev_v)) = active.insert(k, (s, vel.as_int())) {
                            let dur = (s - prev_s).clamp(0.04, 4.0);
                            if dur >= 0.04 {
                                notes.push(RawNote {
                                    start_sec: prev_s,
                                    dur_sec: dur,
                                    midi: k,
                                    _vel: prev_v,
                                });
                            }
                        }
                    }
                    MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                        let k = key.as_int();
                        if let Some((prev_s, prev_v)) = active.remove(&k) {
                            let s = tick_to_sec(tick);
                            let dur = (s - prev_s).clamp(0.04, 4.0);
                            if dur >= 0.04 {
                                notes.push(RawNote {
                                    start_sec: prev_s,
                                    dur_sec: dur,
                                    midi: k,
                                    _vel: prev_v,
                                });
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    if notes.len() < 40 {
        return None;
    }
    notes.sort_by(|a, b| a.start_sec.total_cmp(&b.start_sec));

    // Normalize start time to 0.0
    let t0 = notes[0].start_sec;
    for n in &mut notes {
        n.start_sec -= t0;
    }

    // Use median tempo from MIDI meta-events if present, otherwise 0.55s/beat (~109 BPM).
    let beat_sec = if tempos.len() > 1 {
        let mut us_list: Vec<u32> = tempos.iter().map(|&(_, u)| u).collect();
        us_list.sort_unstable();
        (us_list[us_list.len() / 2] as f64 / 1_000_000.0).clamp(0.35, 0.90)
    } else {
        0.55
    };

    Some((notes, beat_sec))
}

/// Converts a semitone offset relative to the key tonic into `(diatonic_degree, accidental)`.
fn semitone_to_degree(rel_semi: i32, is_minor: bool) -> (i8, i8) {
    let scale: &[i32; 7] = if is_minor {
        &[0, 2, 3, 5, 7, 8, 10]
    } else {
        &[0, 2, 4, 5, 7, 9, 11]
    };
    let oct = rel_semi.div_euclid(12);
    let pc = rel_semi.rem_euclid(12);

    for (deg, &s) in scale.iter().enumerate() {
        if s == pc {
            return ((oct * 7 + deg as i32).clamp(-14, 21) as i8, 0);
        }
    }
    // Nearest lower scale degree + sharp accidental
    for (deg, &s) in scale.iter().enumerate().rev() {
        if s < pc {
            return (
                (oct * 7 + deg as i32).clamp(-14, 21) as i8,
                (pc - s).clamp(-1, 1) as i8,
            );
        }
    }
    ((oct * 7).clamp(-14, 21) as i8, 0)
}

/// Quantized symbolic note inside a 16-step (4/4 16th-note) bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridNote {
    pub step: u8,    // 0..15
    pub rel: i8,     // semitones relative to tonic at C5 (72) for melody
    pub dur: u8,     // 1..16 (in 16th-notes)
}

pub fn encode_bar_tokens(notes: &[GridNote]) -> String {
    notes
        .iter()
        .map(|n| format!("{}:{:+}:{}", n.step, n.rel, n.dur))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn decode_bar_tokens(s: &str) -> Vec<GridNote> {
    let mut out = Vec::new();
    for tok in s.split_whitespace() {
        let mut parts = tok.split(':');
        let (Some(st_s), Some(rel_s), Some(dur_s)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        if let (Ok(step), Ok(rel), Ok(dur)) = (
            st_s.parse::<u8>(),
            rel_s.parse::<i8>(),
            dur_s.parse::<u8>(),
        ) {
            if step < 16 && (-24..=24).contains(&rel) && (1..=16).contains(&dur) {
                out.push(GridNote { step, rel, dur });
            }
        }
    }
    out.sort_by_key(|n| n.step);
    out
}

/// Returns true only if `gnotes` forms a singable, legato, stepwise-dominant cantabile melody:
/// - 4..=8 notes per bar
/// - Enters near the downbeat (first note at step <= 4) so bars don't start with half-bar gaps
/// - Max onset gap between consecutive notes <= 5 sixteenths (no distracting mid-bar holes)
/// - Total pitch span <= 12 semitones (within 1 octave)
/// - Maximum single adjacent leap <= 7 semitones (perfect 5th)
/// - Average adjacent interval <= 3.6 semitones
/// - At least 50% of melodic steps are conjunct (1..=3 semitones)
fn is_cantabile_melody(gnotes: &[GridNote]) -> bool {
    if gnotes.len() < 4 || gnotes.len() > 8 {
        return false;
    }
    if gnotes[0].step > 4 {
        return false;
    }
    let min_p = gnotes.iter().map(|n| n.rel).min().unwrap_or(0);
    let max_p = gnotes.iter().map(|n| n.rel).max().unwrap_or(0);
    if max_p - min_p > 12 || max_p - min_p < 2 {
        return false;
    }
    let mut sum_iv = 0i32;
    let mut stepwise = 0usize;
    let intervals = gnotes.len() - 1;
    for w in gnotes.windows(2) {
        if w[1].step.saturating_sub(w[0].step) > 5 {
            return false;
        }
        let iv = (w[1].rel as i32 - w[0].rel as i32).abs();
        if iv > 7 {
            return false;
        }
        if (1..=3).contains(&iv) {
            stepwise += 1;
        }
        sum_iv += iv;
    }
    let avg_iv = sum_iv as f32 / intervals as f32;
    avg_iv <= 3.6 && (stepwise * 2 >= intervals)
}

/// Extends choppy staccato durations into singing piano legato while preserving intentional rests.
fn apply_legato_durations(gnotes: &mut [GridNote]) {
    let n = gnotes.len();
    for i in 0..n {
        if i + 1 < n {
            let gap = gnotes[i + 1].step.saturating_sub(gnotes[i].step).max(1);
            if gnotes[i].dur < gap {
                gnotes[i].dur = gap;
            }
        } else {
            let rem = 16u8.saturating_sub(gnotes[i].step).max(1);
            // Sustain final note nicely toward the end of the bar (leaving at most an 8th breath if long)
            let target = if rem >= 4 { rem.min(4) } else { rem };
            if gnotes[i].dur < target {
                gnotes[i].dur = target;
            }
        }
    }
}

fn bar_tension_bucket(notes: &[GridNote]) -> &'static str {
    let n = notes.len();
    let high_reg = notes.iter().filter(|x| x.rel >= 9).count();
    if n <= 3 && high_reg == 0 {
        "low"
    } else if n >= 7 || high_reg >= 3 {
        "high"
    } else {
        "mid"
    }
}

fn classify_harmonic_function(notes: &[RawNote], tonic_pc: i32) -> HarmonicFunction {
    let mut tonic_w = 0.0;
    let mut predom_w = 0.0;
    let mut dom_w = 0.0;
    for n in notes {
        let pc = (n.midi as i32 - tonic_pc).rem_euclid(12);
        let w = n.dur_sec.clamp(0.05, 1.5);
        match pc {
            0 | 3 | 4 => tonic_w += w,
            2 | 5 | 8 | 9 => predom_w += w,
            7 | 10 | 11 => dom_w += w,
            _ => {}
        }
    }
    if dom_w >= tonic_w && dom_w >= predom_w {
        HarmonicFunction::Dominant
    } else if predom_w >= tonic_w {
        HarmonicFunction::Predominant
    } else {
        HarmonicFunction::Tonic
    }
}

struct FileMiningResult {
    phrase_pairs: Vec<(String, String)>,
    mel_frags: Vec<Fragment>,
    acc_frags: Vec<Fragment>,
    bas_frags: Vec<Fragment>,
}

fn mine_single_file(path: &Path, file_idx: usize) -> Option<FileMiningResult> {
    let (notes, beat_sec) = parse_midi_notes(path)?;
    let (tonic_pc, is_minor) = detect_key(&notes);
    let bar_sec = beat_sec * 4.0;
    let step_sec = bar_sec / 16.0;
    let total_sec = notes.last()?.start_sec;
    let num_bars = ((total_sec / bar_sec).floor() as usize).min(120);
    if num_bars < 4 {
        return None;
    }

    // Group raw notes into bars
    let mut bars: Vec<Vec<&RawNote>> = vec![Vec::new(); num_bars];
    for n in &notes {
        let b = (n.start_sec / bar_sec).floor() as usize;
        if b < num_bars {
            bars[b].push(n);
        }
    }

    let mode_tag = if is_minor { "min" } else { "maj" };
    let tonic_c5 = 72 + tonic_pc; // C5 + tonic offset (72..83)
    let tonic_c4 = 60 + tonic_pc;
    let tonic_c3 = 48 + tonic_pc;

    let mut melody_bars: Vec<Option<Vec<GridNote>>> = Vec::with_capacity(num_bars);
    let mut mel_frags = Vec::new();
    let mut acc_frags = Vec::new();
    let mut bas_frags = Vec::new();

    for (b_idx, bar_notes) in bars.iter().enumerate() {
        let bar_start = b_idx as f64 * bar_sec;
        // Skyline right-hand melody: keep highest note per 16th-note step with MIDI >= 58
        let mut step_mel: [Option<(u8, u8)>; 16] = [None; 16]; // (midi, dur_steps)
        let mut step_acc: [Option<(u8, u8)>; 16] = [None; 16];
        let mut step_bas: [Option<(u8, u8)>; 16] = [None; 16];

        for &n in bar_notes {
            let rel_t = (n.start_sec - bar_start).max(0.0);
            let step = ((rel_t / step_sec).round() as usize).min(15);
            let dur_steps = ((n.dur_sec / step_sec).round() as usize).clamp(1, 16 - step) as u8;

            if n.midi >= 60 {
                match step_mel[step] {
                    None => step_mel[step] = Some((n.midi, dur_steps)),
                    Some((prev_m, _)) if n.midi > prev_m => {
                        step_mel[step] = Some((n.midi, dur_steps));
                    }
                    _ => {}
                }
            } else if n.midi >= 48 {
                if step_acc[step].is_none() {
                    step_acc[step] = Some((n.midi, dur_steps));
                }
            } else if n.midi >= 33 {
                match step_bas[step] {
                    None => step_bas[step] = Some((n.midi, dur_steps)),
                    Some((prev_m, _)) if n.midi < prev_m => {
                        step_bas[step] = Some((n.midi, dur_steps));
                    }
                    _ => {}
                }
            }
        }

        // Convert melody skyline to compact GridNotes without per-note octave-wrapping jumps:
        // shift the entire bar by whole octaves so its mean pitch sits near tonic_c5.
        let raw_mel: Vec<(u8, u8, u8)> = step_mel
            .iter()
            .enumerate()
            .filter_map(|(st, item)| item.map(|(m, d)| (st as u8, m, d)))
            .collect();
        let mut gnotes = Vec::with_capacity(raw_mel.len());
        if !raw_mel.is_empty() {
            let mean_midi = raw_mel.iter().map(|&(_, m, _)| m as i32).sum::<i32>() / raw_mel.len() as i32;
            let mut oct_shift = 0i32;
            while mean_midi + oct_shift - tonic_c5 > 10 {
                oct_shift -= 12;
            }
            while mean_midi + oct_shift - tonic_c5 < -6 {
                oct_shift += 12;
            }
            for (st, midi, dur) in raw_mel {
                let rel = (midi as i32 + oct_shift - tonic_c5).clamp(-12, 19);
                gnotes.push(GridNote {
                    step: st,
                    rel: rel as i8,
                    dur,
                });
            }
        }
        if is_cantabile_melody(&gnotes) {
            apply_legato_durations(&mut gnotes);
            melody_bars.push(Some(gnotes.clone()));

            // Also sample candidate Melody fragments (every 7th bar to keep diversity high)
            if mel_frags.len() < 2 && b_idx % 7 == 1 {
                let owned_bar: Vec<RawNote> = bar_notes.iter().map(|n| (**n).clone()).collect();
                let func = classify_harmonic_function(&owned_bar, tonic_pc);
                let rel_notes: Vec<RelativeNote> = gnotes
                    .iter()
                    .map(|g| {
                        let (deg, acc) = semitone_to_degree(g.rel as i32, is_minor);
                        RelativeNote {
                            offset: g.step as u32 * (PPQN / 4),
                            duration: (g.dur as u32 * (PPQN / 4)).min(PPQN * 4 - g.step as u32 * (PPQN / 4)),
                            pitch: PitchAnchor::ScaleDegree {
                                degree: deg,
                                accidental: acc,
                            },
                            octave_offset: 0,
                            velocity: 90,
                        }
                    })
                    .collect();
                let tension = TensionMetrics::estimate_from_notes(&rel_notes, PPQN * 4);
                mel_frags.push(Fragment {
                    id: format!("maestro_mel_{file_idx}_{b_idx}"),
                    role: VoiceRole::Melody,
                    length: PPQN * 4,
                    functions: vec![func],
                    tension: Some(tension),
                    notes: rel_notes,
                    allow_tail_glue: true,
                });
            }
        } else {
            melody_bars.push(None);
        }

        // Sample Accompaniment fragment
        if acc_frags.len() < 2 && b_idx % 9 == 2 {
            let acc_notes: Vec<RelativeNote> = step_acc
                .iter()
                .enumerate()
                .filter_map(|(st, it)| it.map(|(m, d)| (st, m, d)))
                .take(8)
                .map(|(st, midi, dur)| {
                    let rel = (midi as i32 - tonic_c4).clamp(-12, 12);
                    let (deg, acc) = semitone_to_degree(rel, is_minor);
                    RelativeNote {
                        offset: st as u32 * (PPQN / 4),
                        duration: (dur as u32 * (PPQN / 4)).min(PPQN * 4 - st as u32 * (PPQN / 4)),
                        pitch: PitchAnchor::ScaleDegree {
                            degree: deg,
                            accidental: acc,
                        },
                        octave_offset: 0,
                        velocity: 74,
                    }
                })
                .collect();
            if acc_notes.len() >= 2 {
                let owned_bar: Vec<RawNote> = bar_notes.iter().map(|n| (**n).clone()).collect();
                let func = classify_harmonic_function(&owned_bar, tonic_pc);
                let tension = TensionMetrics::estimate_from_notes(&acc_notes, PPQN * 4);
                acc_frags.push(Fragment {
                    id: format!("maestro_acc_{file_idx}_{b_idx}"),
                    role: VoiceRole::Accompaniment,
                    length: PPQN * 4,
                    functions: vec![func],
                    tension: Some(tension),
                    notes: acc_notes,
                    allow_tail_glue: false,
                });
            }
        }

        // Sample Bass fragment
        if bas_frags.len() < 2 && b_idx % 9 == 3 {
            let bas_notes: Vec<RelativeNote> = step_bas
                .iter()
                .enumerate()
                .filter_map(|(st, it)| it.map(|(m, d)| (st, m, d)))
                .take(6)
                .map(|(st, midi, dur)| {
                    let rel = (midi as i32 - tonic_c3).clamp(-12, 12);
                    let (deg, acc) = semitone_to_degree(rel, is_minor);
                    RelativeNote {
                        offset: st as u32 * (PPQN / 4),
                        duration: (dur as u32 * (PPQN / 4)).min(PPQN * 4 - st as u32 * (PPQN / 4)),
                        pitch: PitchAnchor::ScaleDegree {
                            degree: deg,
                            accidental: acc,
                        },
                        octave_offset: 0,
                        velocity: 82,
                    }
                })
                .collect();
            if !bas_notes.is_empty() {
                let owned_bar: Vec<RawNote> = bar_notes.iter().map(|n| (**n).clone()).collect();
                let func = classify_harmonic_function(&owned_bar, tonic_pc);
                let tension = TensionMetrics::estimate_from_notes(&bas_notes, PPQN * 4);
                bas_frags.push(Fragment {
                    id: format!("maestro_bas_{file_idx}_{b_idx}"),
                    role: VoiceRole::Bass,
                    length: PPQN * 4,
                    functions: vec![func],
                    tension: Some(tension),
                    notes: bas_notes,
                    allow_tail_glue: false,
                });
            }
        }
    }

    // Build consecutive bar-to-bar phrase pairs for micro-ai training
    let mut phrase_pairs = Vec::new();
    for i in 0..melody_bars.len() {
        let Some(ref cur) = melody_bars[i] else {
            continue;
        };
        let cur_enc = encode_bar_tokens(cur);
        let t_bucket = bar_tension_bucket(cur);
        if i == 0 || melody_bars[i - 1].is_none() {
            let prompt = format!("M:{mode_tag} T:{t_bucket} START");
            phrase_pairs.push((prompt, cur_enc));
        } else if let Some(ref prev) = melody_bars[i - 1] {
            // Only pair consecutive bars with smooth melodic voice-leading across the barline (<= 5 semitones)
            let prev_end = prev.last().map(|n| n.rel as i32).unwrap_or(0);
            let cur_start = cur.first().map(|n| n.rel as i32).unwrap_or(0);
            if (cur_start - prev_end).abs() <= 5 {
                let prev_enc = encode_bar_tokens(prev);
                let prompt = format!("M:{mode_tag} T:{t_bucket} P:{prev_enc}");
                phrase_pairs.push((prompt, cur_enc));
            }
        }
        if phrase_pairs.len() >= 32 {
            break;
        }
    }

    Some(FileMiningResult {
        phrase_pairs,
        mel_frags,
        acc_frags,
        bas_frags,
    })
}

pub struct MineSummary {
    pub files_scanned: usize,
    pub files_parsed: usize,
    pub train_pairs: usize,
    pub val_pairs: usize,
    pub maestro_fragments: usize,
}

/// Mines all MIDI files in `midi_dir` in parallel, writing:
/// - `maestro_json_out`: curated `FragmentLibrary` JSON for `StylePack::Maestro`
/// - `train_tsv_out` & `val_tsv_out`: symbolic bar-to-bar piano phrase dataset for `micro-ai`
pub fn mine_piano_corpus(
    midi_dir: &Path,
    maestro_json_out: &Path,
    train_tsv_out: &Path,
    val_tsv_out: &Path,
    max_train_pairs: usize,
    val_count: usize,
) -> Result<MineSummary, String> {
    let mut midi_files: Vec<PathBuf> = fs::read_dir(midi_dir)
        .map_err(|e| format!("Failed to read {}: {e}", midi_dir.display()))?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| {
            p.extension()
                .and_then(|s| s.to_str())
                .map(|ext| ext.eq_ignore_ascii_case("mid") || ext.eq_ignore_ascii_case("midi"))
                .unwrap_or(false)
        })
        .collect();
    midi_files.sort();
    let files_scanned = midi_files.len();

    let results: Vec<FileMiningResult> = midi_files
        .par_iter()
        .enumerate()
        .filter_map(|(idx, p)| mine_single_file(p, idx))
        .collect();
    let files_parsed = results.len();

    // Collect balanced, deduplicated Maestro DNA fragments (target ~90 mel, ~60 acc, ~60 bas = ~210 curated fragments)
    let mut seen_sigs: HashSet<String> = HashSet::new();
    let mut selected_frags: Vec<Fragment> = Vec::new();
    let mut counts: HashMap<(VoiceRole, HarmonicFunction), usize> = HashMap::new();

    let mut all_frags = Vec::new();
    let mut all_pairs: Vec<(String, String)> = Vec::new();
    for r in results {
        all_pairs.extend(r.phrase_pairs);
        all_frags.extend(r.mel_frags);
        all_frags.extend(r.acc_frags);
        all_frags.extend(r.bas_frags);
    }

    for mut f in all_frags {
        let cap = match f.role {
            VoiceRole::Melody => 32,
            VoiceRole::Accompaniment => 22,
            VoiceRole::Bass => 22,
        };
        let func = f.functions[0];
        let entry = counts.entry((f.role, func)).or_insert(0);
        if *entry >= cap {
            continue;
        }
        let sig = format!("{:?}:{:?}:{}", f.role, func, f.notes.len());
        let note_sig: String = f
            .notes
            .iter()
            .map(|n| format!("{}:{:?}", n.offset, n.pitch))
            .collect::<Vec<_>>()
            .join(",");
        let full_sig = format!("{sig}|{note_sig}");
        if seen_sigs.insert(full_sig) {
            *entry += 1;
            let role_tag = match f.role {
                VoiceRole::Melody => "mel",
                VoiceRole::Accompaniment => "acc",
                VoiceRole::Bass => "bas",
            };
            let func_tag = match func {
                HarmonicFunction::Tonic => "ton",
                HarmonicFunction::Predominant => "pre",
                HarmonicFunction::Dominant => "dom",
                HarmonicFunction::Cadential => "cad",
                HarmonicFunction::Passing => "pas",
            };
            f.id = format!("maestro_{role_tag}_{func_tag}_{:02}", *entry);
            selected_frags.push(f);
        }
    }

    let maestro_fragments = selected_frags.len();
    let lib = FragmentLibrary {
        fragments: selected_frags,
    };
    let json_text =
        serde_json::to_string_pretty(&lib).map_err(|e| format!("JSON serialize failed: {e}"))?;
    if let Some(parent) = maestro_json_out.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(maestro_json_out, json_text)
        .map_err(|e| format!("Failed to write {}: {e}", maestro_json_out.display()))?;

    // Deterministically shuffle phrase pairs and split train / val
    let mut seed: u64 = 0x5EED_CAFE_1787_2026;
    for i in (1..all_pairs.len()).rev() {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let j = (seed as usize) % (i + 1);
        all_pairs.swap(i, j);
    }

    let val_n = val_count.min(all_pairs.len() / 10);
    let val_pairs = all_pairs[..val_n].to_vec();
    let train_end = (val_n + max_train_pairs).min(all_pairs.len());
    let train_pairs = all_pairs[val_n..train_end].to_vec();

    if let Some(parent) = train_tsv_out.parent() {
        let _ = fs::create_dir_all(parent);
    }
    micro_ai::dataset::save_tsv(train_tsv_out.to_str().unwrap(), &train_pairs)
        .map_err(|e| format!("Failed to save train TSV: {e}"))?;
    micro_ai::dataset::save_tsv(val_tsv_out.to_str().unwrap(), &val_pairs)
        .map_err(|e| format!("Failed to save val TSV: {e}"))?;

    Ok(MineSummary {
        files_scanned,
        files_parsed,
        train_pairs: train_pairs.len(),
        val_pairs: val_pairs.len(),
        maestro_fragments,
    })
}
