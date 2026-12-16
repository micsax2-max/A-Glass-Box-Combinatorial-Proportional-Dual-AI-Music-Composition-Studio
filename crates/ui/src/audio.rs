use wuerfel_engine::{SolvedComposition, Tick, VoiceRole, PPQN};

#[derive(Debug, Clone)]
pub struct ScheduledNote {
    pub start_sec: f64,
    pub dur_sec: f64,
    pub freq: f32,
    pub gain: f32,
    pub timbre: u8, // 0 = melody, 1 = accomp, 2 = bass
    pub midi: u8,
    pub velocity: u8,
}

#[derive(Debug, Clone)]
pub struct Sf2PresetInfo {
    pub bank: i32,
    pub program: i32,
    pub name: String,
}

pub fn midi_to_freq(midi: u8) -> f32 {
    440.0 * 2.0f32.powf((midi as f32 - 69.0) / 12.0)
}

pub fn build_work_schedule(sections: &[&SolvedComposition]) -> (Vec<ScheduledNote>, f64) {
    let mut notes = Vec::new();
    let mut cursor_sec = 0.0f64;

    for comp in sections {
        let sec_per_tick = 60.0 / (comp.template.bpm.max(20) as f64 * PPQN as f64);
        let bar_ticks = comp.template.time_signature.bar_ticks();
        let sec_ticks = comp.template.bars.len() as Tick * bar_ticks;
        let sec_dur = sec_ticks as f64 * sec_per_tick;

        for (role, timbre, vol_scale) in [
            (VoiceRole::Melody, 0u8, 0.24f32),
            (VoiceRole::Accompaniment, 1u8, 0.12f32),
            (VoiceRole::Bass, 2u8, 0.22f32),
        ] {
            if let Some(bars) = comp.tracks.get(&role) {
                for bar in bars {
                    let bar_start = bar.bar_index as Tick * bar_ticks;
                    for n in &bar.notes {
                        let start_sec = cursor_sec + (bar_start + n.offset) as f64 * sec_per_tick;
                        let dur_sec = (n.duration as f64 * sec_per_tick).max(0.04);
                        notes.push(ScheduledNote {
                            start_sec,
                            dur_sec,
                            freq: midi_to_freq(n.midi),
                            gain: (n.velocity as f32 / 127.0) * vol_scale,
                            timbre,
                            midi: n.midi,
                            velocity: n.velocity.clamp(1, 127),
                        });
                    }
                }
            }
        }
        cursor_sec += sec_dur;
    }

    (notes, cursor_sec)
}

// ============================================================================
// NATIVE AUDIO ENGINE (cpal zero-config polyphonic electric-piano synth)
// ============================================================================
#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use super::*;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Copy)]
    enum MidiEvKind {
        NoteOn(u8, u8),
        NoteOff(u8),
        Pedal(u8),
    }

    #[derive(Clone, Copy)]
    struct MidiSchedEvent {
        time_sec: f64,
        slot: usize,
        kind: MidiEvKind,
    }

    struct SynthState {
        notes: Vec<ScheduledNote>,
        total_sec: f64,
        sample_idx: u64,
        sample_rate: f64,
        playing: bool,
        #[cfg(not(target_os = "android"))]
        sf_fonts: [Option<Arc<rustysynth::SoundFont>>; 3],
        #[cfg(not(target_os = "android"))]
        sf_synths: [Option<rustysynth::Synthesizer>; 3],
        #[cfg(not(target_os = "android"))]
        sf_programs: [(i32, i32); 3], // (bank, program)
        #[cfg(not(target_os = "android"))]
        sf_volumes: [f32; 3],
        #[cfg(not(target_os = "android"))]
        midi_events: Vec<MidiSchedEvent>,
        #[cfg(not(target_os = "android"))]
        next_ev: usize,
    }

    pub struct AudioPlayer {
        stream: Option<cpal::Stream>,
        state: Arc<Mutex<SynthState>>,
        active: Arc<AtomicBool>,
        init_attempted: bool,
    }

    #[cfg(not(target_os = "android"))]
    fn build_sf2_events(
        sections: &[&SolvedComposition],
        sustain_pedal: bool,
    ) -> Vec<MidiSchedEvent> {
        let mut evs = Vec::new();
        let mut cursor_sec = 0.0f64;

        for comp in sections {
            let sec_per_tick = 60.0 / (comp.template.bpm.max(20) as f64 * PPQN as f64);
            let bar_ticks = comp.template.time_signature.bar_ticks();
            let n_bars = comp.template.bars.len();
            let bar_sec = bar_ticks as f64 * sec_per_tick;

            if sustain_pedal {
                for b in 0..n_bars {
                    let b_start = cursor_sec + b as f64 * bar_sec;
                    let b_end = b_start + bar_sec;
                    for slot in [0usize, 1usize] {
                        evs.push(MidiSchedEvent {
                            time_sec: b_start + 0.015,
                            slot,
                            kind: MidiEvKind::Pedal(127),
                        });
                        evs.push(MidiSchedEvent {
                            time_sec: (b_end - 0.018).max(b_start + 0.02),
                            slot,
                            kind: MidiEvKind::Pedal(0),
                        });
                    }
                }
            }

            for (role, slot) in [
                (VoiceRole::Melody, 0usize),
                (VoiceRole::Accompaniment, 1usize),
                (VoiceRole::Bass, 2usize),
            ] {
                if let Some(bars) = comp.tracks.get(&role) {
                    for bar in bars {
                        let bar_start = bar.bar_index as Tick * bar_ticks;
                        for n in &bar.notes {
                            let start_sec =
                                cursor_sec + (bar_start + n.offset) as f64 * sec_per_tick;
                            let dur_sec = (n.duration as f64 * sec_per_tick).max(0.04);
                            evs.push(MidiSchedEvent {
                                time_sec: start_sec,
                                slot,
                                kind: MidiEvKind::NoteOn(n.midi, n.velocity.clamp(1, 127)),
                            });
                            evs.push(MidiSchedEvent {
                                time_sec: start_sec + dur_sec,
                                slot,
                                kind: MidiEvKind::NoteOff(n.midi),
                            });
                        }
                    }
                }
            }
            cursor_sec += n_bars as f64 * bar_sec;
        }

        evs.sort_by(|a, b| a.time_sec.total_cmp(&b.time_sec));
        evs
    }

    fn render_fallback_sample(
        st: &SynthState,
        t: f64,
        skip_slots: [bool; 3],
    ) -> f32 {
        let mut mix = 0.0f32;
        for n in &st.notes {
            let slot = (n.timbre as usize).min(2);
            if skip_slots[slot] {
                continue;
            }
            let dt = t - n.start_sec;
            if dt < 0.0 || dt > n.dur_sec + 0.35 {
                continue;
            }
            let dt_f = dt as f32;
            let dur_f = n.dur_sec as f32;
            let attack = (dt_f / 0.012).min(1.0);
            let decay = (-dt_f * 2.2).exp();
            let release = if dt_f > dur_f {
                (1.0 - (dt_f - dur_f) / 0.35).max(0.0)
            } else {
                1.0
            };
            let env = attack * (0.25 + 0.75 * decay) * release;
            let phase = 2.0 * std::f32::consts::PI * n.freq * dt_f;
            let wave = match n.timbre {
                0 => {
                    phase.sin()
                        + 0.30 * (2.0 * phase).sin() * (-dt_f * 5.0).exp()
                        + 0.12 * (3.0 * phase).sin() * (-dt_f * 8.0).exp()
                }
                1 => phase.sin() + 0.18 * (2.0 * phase).sin(),
                _ => phase.sin() + 0.35 * (2.0 * phase).sin() * (-dt_f * 3.0).exp(),
            };
            mix += wave * env * n.gain;
        }
        (mix * 0.85).tanh()
    }

    /// Renders a stereo block `[left, right]` mixing any loaded `rustysynth` SF2 voice synths
    /// seamlessly with the built-in synth for unloaded slots.
    fn render_stereo_block(
        st: &mut SynthState,
        active: &AtomicBool,
        out_l: &mut [f32],
        out_r: &mut [f32],
    ) {
        let frames = out_l.len();
        out_l.fill(0.0);
        out_r.fill(0.0);

        let sr = st.sample_rate.max(8000.0);
        let t_start = st.sample_idx as f64 / sr;
        if t_start > st.total_sec + 1.2 {
            st.playing = false;
            active.store(false, Ordering::Relaxed);
            return;
        }

        #[cfg(not(target_os = "android"))]
        let has_sf = [
            st.sf_synths[0].is_some(),
            st.sf_synths[1].is_some(),
            st.sf_synths[2].is_some(),
        ];
        #[cfg(target_os = "android")]
        let has_sf = [false, false, false];

        // 1. Dispatch MIDI events & render loaded SF2 voice synths in sub-blocks of 64 frames
        #[cfg(not(target_os = "android"))]
        if has_sf[0] || has_sf[1] || has_sf[2] {
            let mut pos = 0usize;
            let mut tmp_l = [0.0f32; 64];
            let mut tmp_r = [0.0f32; 64];
            while pos < frames {
                let chunk = (frames - pos).min(64);
                let chunk_t = (st.sample_idx + pos as u64) as f64 / sr;
                while st.next_ev < st.midi_events.len()
                    && st.midi_events[st.next_ev].time_sec <= chunk_t
                {
                    let ev = st.midi_events[st.next_ev];
                    st.next_ev += 1;
                    if let Some(ref mut synth) = st.sf_synths[ev.slot] {
                        match ev.kind {
                            MidiEvKind::NoteOn(k, v) => {
                                synth.note_on(0, k as i32, v as i32);
                            }
                            MidiEvKind::NoteOff(k) => {
                                synth.note_off(0, k as i32);
                            }
                            MidiEvKind::Pedal(val) => {
                                synth.process_midi_message(0, 0xB0, 64, val as i32);
                            }
                        }
                    }
                }
                for slot in 0..3 {
                    if let Some(ref mut synth) = st.sf_synths[slot] {
                        let vol = st.sf_volumes[slot];
                        synth.render(&mut tmp_l[..chunk], &mut tmp_r[..chunk]);
                        for i in 0..chunk {
                            out_l[pos + i] += tmp_l[i] * vol;
                            out_r[pos + i] += tmp_r[i] * vol;
                        }
                    }
                }
                pos += chunk;
            }
        }

        // 2. Render built-in fallback synth for any voice slots that do NOT have an SF2 loaded
        if !has_sf[0] || !has_sf[1] || !has_sf[2] {
            for f in 0..frames {
                let t = (st.sample_idx + f as u64) as f64 / sr;
                let s = render_fallback_sample(st, t, has_sf);
                out_l[f] += s;
                out_r[f] += s;
            }
        }

        // Soft limiter to prevent clipping when layering 3 rich SoundFonts
        for f in 0..frames {
            out_l[f] = out_l[f].tanh();
            out_r[f] = out_r[f].tanh();
        }
        st.sample_idx += frames as u64;
    }

    impl AudioPlayer {
        pub fn new() -> Self {
            let state = Arc::new(Mutex::new(SynthState {
                notes: Vec::new(),
                total_sec: 0.0,
                sample_idx: 0,
                sample_rate: 44100.0,
                playing: false,
                #[cfg(not(target_os = "android"))]
                sf_fonts: [None, None, None],
                #[cfg(not(target_os = "android"))]
                sf_synths: [None, None, None],
                #[cfg(not(target_os = "android"))]
                sf_programs: [(0, 0), (0, 48), (0, 42)],
                #[cfg(not(target_os = "android"))]
                sf_volumes: [0.95, 0.70, 0.85],
                #[cfg(not(target_os = "android"))]
                midi_events: Vec::new(),
                #[cfg(not(target_os = "android"))]
                next_ev: 0,
            }));
            let active = Arc::new(AtomicBool::new(false));
            Self {
                stream: None,
                state,
                active,
                init_attempted: false,
            }
        }

        #[cfg(not(target_os = "android"))]
        fn rebuild_slot_synth(st: &mut SynthState, slot: usize) {
            if let Some(ref sf) = st.sf_fonts[slot] {
                let mut settings =
                    rustysynth::SynthesizerSettings::new(st.sample_rate.round() as i32);
                settings.enable_reverb_and_chorus = true;
                if let Ok(mut synth) = rustysynth::Synthesizer::new(sf, &settings) {
                    let (bank, prog) = st.sf_programs[slot];
                    synth.process_midi_message(0, 0xB0, 0, bank);
                    synth.process_midi_message(0, 0xC0, prog, 0);
                    st.sf_synths[slot] = Some(synth);
                }
            }
        }

        #[cfg(not(target_os = "android"))]
        fn extract_presets(sf: &rustysynth::SoundFont) -> Vec<Sf2PresetInfo> {
            let mut list: Vec<Sf2PresetInfo> = sf
                .get_presets()
                .iter()
                .filter(|p| p.get_bank_number() < 128) // exclude percussion kit by default
                .map(|p| Sf2PresetInfo {
                    bank: p.get_bank_number(),
                    program: p.get_patch_number(),
                    name: p.get_name().trim().to_string(),
                })
                .collect();
            list.sort_by_key(|p| (p.bank, p.program));
            list
        }

        /// Loads a `.sf2` SoundFont into a single voice slot (`0=Melody, 1=Accomp, 2=Bass`).
        #[cfg(not(target_os = "android"))]
        pub fn load_soundfont_slot(
            &mut self,
            slot: usize,
            path: &std::path::Path,
        ) -> Result<Vec<Sf2PresetInfo>, String> {
            self.ensure_stream();
            let mut file =
                std::fs::File::open(path).map_err(|e| format!("Failed to open SF2: {e}"))?;
            let sf = Arc::new(
                rustysynth::SoundFont::new(&mut file)
                    .map_err(|e| format!("Invalid SF2 file: {e:?}"))?,
            );
            let presets = Self::extract_presets(&sf);
            if let Ok(mut st) = self.state.lock() {
                let s = slot.min(2);
                if let Some(first) = presets.first() {
                    // Keep existing program if it exists in this SF2, else select first preset
                    let cur = st.sf_programs[s];
                    if !presets.iter().any(|p| (p.bank, p.program) == cur) {
                        st.sf_programs[s] = (first.bank, first.program);
                    }
                }
                st.sf_fonts[s] = Some(sf);
                Self::rebuild_slot_synth(&mut st, s);
            }
            Ok(presets)
        }

        /// Loads one GM `.sf2` SoundFont into all 3 voices (sharing a single `Arc<SoundFont>` in RAM!).
        #[cfg(not(target_os = "android"))]
        pub fn load_soundfont_all(
            &mut self,
            path: &std::path::Path,
        ) -> Result<Vec<Sf2PresetInfo>, String> {
            self.ensure_stream();
            let mut file =
                std::fs::File::open(path).map_err(|e| format!("Failed to open SF2: {e}"))?;
            let sf = Arc::new(
                rustysynth::SoundFont::new(&mut file)
                    .map_err(|e| format!("Invalid SF2 file: {e:?}"))?,
            );
            let presets = Self::extract_presets(&sf);
            if let Ok(mut st) = self.state.lock() {
                for s in 0..3 {
                    if let Some(first) = presets.first() {
                        let cur = st.sf_programs[s];
                        if !presets.iter().any(|p| (p.bank, p.program) == cur) {
                            st.sf_programs[s] = (first.bank, first.program);
                        }
                    }
                    st.sf_fonts[s] = Some(Arc::clone(&sf));
                    Self::rebuild_slot_synth(&mut st, s);
                }
            }
            Ok(presets)
        }

        #[cfg(not(target_os = "android"))]
        pub fn set_slot_program(&mut self, slot: usize, bank: i32, program: i32) {
            if let Ok(mut st) = self.state.lock() {
                let s = slot.min(2);
                st.sf_programs[s] = (bank, program);
                if let Some(ref mut synth) = st.sf_synths[s] {
                    synth.process_midi_message(0, 0xB0, 0, bank);
                    synth.process_midi_message(0, 0xC0, program, 0);
                }
            }
        }

        #[cfg(not(target_os = "android"))]
        pub fn set_slot_volume(&mut self, slot: usize, vol: f32) {
            if let Ok(mut st) = self.state.lock() {
                st.sf_volumes[slot.min(2)] = vol.clamp(0.0, 1.5);
            }
        }

        #[cfg(not(target_os = "android"))]
        pub fn clear_soundfonts(&mut self) {
            if let Ok(mut st) = self.state.lock() {
                st.sf_fonts = [None, None, None];
                st.sf_synths = [None, None, None];
            }
        }

        #[cfg(not(target_os = "android"))]
        pub fn has_any_soundfont(&self) -> bool {
            self.state
                .lock()
                .map(|st| st.sf_synths.iter().any(|s| s.is_some()))
                .unwrap_or(false)
        }

        fn ensure_stream(&mut self) {
            if self.stream.is_some() || self.init_attempted {
                return;
            }
            self.init_attempted = true;
            let st = Arc::clone(&self.state);
            let act = Arc::clone(&self.active);
            if let Ok(Ok(stream)) = std::panic::catch_unwind(move || Self::init_stream(st, act)) {
                self.stream = Some(stream);
            }
        }

        fn init_stream(
            state: Arc<Mutex<SynthState>>,
            active: Arc<AtomicBool>,
        ) -> Result<cpal::Stream, String> {
            let host = cpal::default_host();
            let device = host
                .default_output_device()
                .ok_or_else(|| "no audio output device".to_string())?;
            let config = device
                .default_output_config()
                .map_err(|e| e.to_string())?;
            let sr = config.sample_rate().0 as f64;
            let channels = config.channels() as usize;
            let sample_format = config.sample_format();
            let stream_cfg: cpal::StreamConfig = config.into();

            if let Ok(mut s) = state.lock() {
                s.sample_rate = sr;
                #[cfg(not(target_os = "android"))]
                for slot in 0..3 {
                    Self::rebuild_slot_synth(&mut s, slot);
                }
            }

            let stream = match sample_format {
                cpal::SampleFormat::F32 => device
                    .build_output_stream(
                        &stream_cfg,
                        move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                            let frames = data.len() / channels.max(1);
                            let Ok(mut st) = state.lock() else { return };
                            if !st.playing {
                                data.fill(0.0);
                                return;
                            }
                            let mut out_l = vec![0.0f32; frames];
                            let mut out_r = vec![0.0f32; frames];
                            render_stereo_block(&mut st, &active, &mut out_l, &mut out_r);
                            for f in 0..frames {
                                let base = f * channels;
                                if channels >= 2 {
                                    data[base] = out_l[f];
                                    data[base + 1] = out_r[f];
                                    for ch in 2..channels {
                                        data[base + ch] = 0.0;
                                    }
                                } else {
                                    data[base] = 0.5 * (out_l[f] + out_r[f]);
                                }
                            }
                        },
                        |err| eprintln!("audio error: {err}"),
                        None,
                    )
                    .map_err(|e| e.to_string())?,
                cpal::SampleFormat::I16 => device
                    .build_output_stream(
                        &stream_cfg,
                        move |data: &mut [i16], _: &cpal::OutputCallbackInfo| {
                            let frames = data.len() / channels.max(1);
                            let Ok(mut st) = state.lock() else { return };
                            if !st.playing {
                                data.fill(0);
                                return;
                            }
                            let mut out_l = vec![0.0f32; frames];
                            let mut out_r = vec![0.0f32; frames];
                            render_stereo_block(&mut st, &active, &mut out_l, &mut out_r);
                            for f in 0..frames {
                                let base = f * channels;
                                if channels >= 2 {
                                    data[base] = (out_l[f] * i16::MAX as f32) as i16;
                                    data[base + 1] = (out_r[f] * i16::MAX as f32) as i16;
                                } else {
                                    data[base] =
                                        (0.5 * (out_l[f] + out_r[f]) * i16::MAX as f32) as i16;
                                }
                            }
                        },
                        |err| eprintln!("audio error: {err}"),
                        None,
                    )
                    .map_err(|e| e.to_string())?,
                cpal::SampleFormat::U16 => device
                    .build_output_stream(
                        &stream_cfg,
                        move |data: &mut [u16], _: &cpal::OutputCallbackInfo| {
                            let frames = data.len() / channels.max(1);
                            let Ok(mut st) = state.lock() else { return };
                            if !st.playing {
                                data.fill(u16::MAX / 2);
                                return;
                            }
                            let mut out_l = vec![0.0f32; frames];
                            let mut out_r = vec![0.0f32; frames];
                            render_stereo_block(&mut st, &active, &mut out_l, &mut out_r);
                            for f in 0..frames {
                                let base = f * channels;
                                let l = ((out_l[f] * 0.5 + 0.5) * u16::MAX as f32) as u16;
                                let r = ((out_r[f] * 0.5 + 0.5) * u16::MAX as f32) as u16;
                                if channels >= 2 {
                                    data[base] = l;
                                    data[base + 1] = r;
                                } else {
                                    data[base] = l;
                                }
                            }
                        },
                        |err| eprintln!("audio error: {err}"),
                        None,
                    )
                    .map_err(|e| e.to_string())?,
                other => return Err(format!("unsupported sample format: {other:?}")),
            };

            stream.play().map_err(|e| e.to_string())?;
            Ok(stream)
        }

        pub fn play(&mut self, comp: &SolvedComposition) {
            self.play_work_with_pedal(&[comp], true);
        }

        pub fn play_work(&mut self, sections: &[&SolvedComposition]) {
            self.play_work_with_pedal(sections, true);
        }

        pub fn play_work_with_pedal(&mut self, sections: &[&SolvedComposition], sustain_pedal: bool) {
            self.ensure_stream();
            let (notes, total_sec) = build_work_schedule(sections);
            #[cfg(not(target_os = "android"))]
            let midi_events = build_sf2_events(sections, sustain_pedal);
            #[cfg(target_os = "android")]
            let _ = sustain_pedal;
            if let Ok(mut st) = self.state.lock() {
                #[cfg(not(target_os = "android"))]
                {
                    for synth in st.sf_synths.iter_mut().flatten() {
                        synth.note_off_all(false);
                        synth.process_midi_message(0, 0xB0, 64, 0);
                    }
                    st.midi_events = midi_events;
                    st.next_ev = 0;
                }
                st.notes = notes;
                st.total_sec = total_sec;
                st.sample_idx = 0;
                st.playing = true;
                self.active.store(true, Ordering::Relaxed);
            }
        }

        pub fn preview_note(&mut self, midi: u8) {
            self.ensure_stream();
            if let Ok(mut st) = self.state.lock() {
                #[cfg(not(target_os = "android"))]
                {
                    for synth in st.sf_synths.iter_mut().flatten() {
                        synth.note_off_all(false);
                    }
                    st.midi_events = vec![
                        MidiSchedEvent {
                            time_sec: 0.0,
                            slot: 0,
                            kind: MidiEvKind::NoteOn(midi, 96),
                        },
                        MidiSchedEvent {
                            time_sec: 0.36,
                            slot: 0,
                            kind: MidiEvKind::NoteOff(midi),
                        },
                    ];
                    st.next_ev = 0;
                }
                st.notes = vec![ScheduledNote {
                    start_sec: 0.0,
                    dur_sec: 0.32,
                    freq: midi_to_freq(midi),
                    gain: 0.25,
                    timbre: 0,
                    midi,
                    velocity: 96,
                }];
                st.total_sec = 0.45;
                st.sample_idx = 0;
                st.playing = true;
                self.active.store(true, Ordering::Relaxed);
            }
        }

        pub fn stop(&mut self) {
            if let Ok(mut st) = self.state.lock() {
                st.playing = false;
                #[cfg(not(target_os = "android"))]
                for synth in st.sf_synths.iter_mut().flatten() {
                    synth.note_off_all(false);
                    synth.process_midi_message(0, 0xB0, 64, 0);
                }
                self.active.store(false, Ordering::Relaxed);
            }
        }

        pub fn is_playing(&self) -> bool {
            self.active.load(Ordering::Relaxed)
        }

        /// Returns normalized playback progress `0.0..=1.0` when playing.
        pub fn progress(&self) -> Option<f32> {
            if !self.is_playing() {
                return None;
            }
            let st = self.state.lock().ok()?;
            if st.total_sec <= 0.0 {
                return None;
            }
            let t = st.sample_idx as f64 / st.sample_rate;
            Some((t / st.total_sec).clamp(0.0, 1.0) as f32)
        }
    }
}

// ============================================================================
// WASM AUDIO ENGINE (Web Audio API polyphonic synth)
// ============================================================================
#[cfg(target_arch = "wasm32")]
mod imp {
    use super::*;
    use web_sys::{AudioContext, OscillatorType};

    pub struct AudioPlayer {
        ctx: Option<AudioContext>,
        start_time: f64,
        total_sec: f64,
        playing: bool,
    }

    impl AudioPlayer {
        pub fn new() -> Self {
            Self {
                ctx: None,
                start_time: 0.0,
                total_sec: 0.0,
                playing: false,
            }
        }

        fn ensure_ctx(&mut self) -> Option<&AudioContext> {
            if self.ctx.is_none() {
                self.ctx = AudioContext::new().ok();
            }
            if let Some(ctx) = &self.ctx {
                let _ = ctx.resume();
            }
            self.ctx.as_ref()
        }

        pub fn play(&mut self, comp: &SolvedComposition) {
            self.play_work(&[comp]);
        }

        pub fn play_work(&mut self, sections: &[&SolvedComposition]) {
            self.stop();
            let (notes, total_sec) = build_work_schedule(sections);
            // Recreate context to cleanly cancel any previously scheduled nodes.
            self.ctx = AudioContext::new().ok();
            let Some(ctx) = self.ctx.as_ref() else {
                return;
            };
            let _ = ctx.resume();
            let base = ctx.current_time() + 0.05;

            for n in &notes {
                let Ok(osc) = ctx.create_oscillator() else { continue };
                let Ok(gain) = ctx.create_gain() else { continue };
                osc.set_type(match n.timbre {
                    0 => OscillatorType::Triangle,
                    1 => OscillatorType::Sine,
                    _ => OscillatorType::Triangle,
                });
                osc.frequency().set_value(n.freq);

                let t0 = base + n.start_sec;
                let t1 = t0 + n.dur_sec;
                let _ = gain.gain().set_value_at_time(0.0001, t0);
                let _ = gain.gain().linear_ramp_to_value_at_time(n.gain, t0 + 0.015);
                let _ = gain
                    .gain()
                    .exponential_ramp_to_value_at_time((n.gain * 0.35).max(0.001), t1);
                let _ = gain
                    .gain()
                    .exponential_ramp_to_value_at_time(0.0001, t1 + 0.18);

                let _ = osc.connect_with_audio_node(&gain);
                let _ = gain.connect_with_audio_node(&ctx.destination());
                let _ = osc.start_with_when(t0);
                let _ = osc.stop_with_when(t1 + 0.22);
            }

            self.start_time = base;
            self.total_sec = total_sec;
            self.playing = true;
        }

        pub fn preview_note(&mut self, midi: u8) {
            let Some(ctx) = self.ensure_ctx() else { return };
            let Ok(osc) = ctx.create_oscillator() else { return };
            let Ok(gain) = ctx.create_gain() else { return };
            osc.set_type(OscillatorType::Triangle);
            osc.frequency().set_value(midi_to_freq(midi));
            let t0 = ctx.current_time();
            let _ = gain.gain().set_value_at_time(0.0001, t0);
            let _ = gain.gain().linear_ramp_to_value_at_time(0.22, t0 + 0.01);
            let _ = gain.gain().exponential_ramp_to_value_at_time(0.0001, t0 + 0.35);
            let _ = osc.connect_with_audio_node(&gain);
            let _ = gain.connect_with_audio_node(&ctx.destination());
            let _ = osc.start_with_when(t0);
            let _ = osc.stop_with_when(t0 + 0.38);
        }

        pub fn stop(&mut self) {
            if let Some(ctx) = self.ctx.take() {
                let _ = ctx.close();
            }
            self.playing = false;
        }

        pub fn is_playing(&self) -> bool {
            if !self.playing {
                return false;
            }
            if let Some(ctx) = &self.ctx {
                ctx.current_time() <= self.start_time + self.total_sec + 0.3
            } else {
                false
            }
        }

        pub fn progress(&self) -> Option<f32> {
            if !self.is_playing() || self.total_sec <= 0.0 {
                return None;
            }
            let ctx = self.ctx.as_ref()?;
            let dt = ctx.current_time() - self.start_time;
            Some((dt / self.total_sec).clamp(0.0, 1.0) as f32)
        }
    }
}

pub use imp::AudioPlayer;
