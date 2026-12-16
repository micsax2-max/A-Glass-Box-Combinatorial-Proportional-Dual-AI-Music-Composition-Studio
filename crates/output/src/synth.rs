use crate::midi::{to_midi_bytes, GmInstrumentMap, MidiError};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rustysynth::{MidiFile, MidiFileSequencer, SoundFont, Synthesizer, SynthesizerSettings};
use std::fs::File;
use std::io::Cursor;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use thiserror::Error;
use wuerfel_engine::SolvedComposition;

#[derive(Debug, Error)]
pub enum AudioError {
    #[error("MIDI encoding error: {0}")]
    Midi(#[from] MidiError),
    #[error("failed to open SoundFont file: {0}")]
    Io(#[from] std::io::Error),
    #[error("SoundFont load error: {0}")]
    SoundFont(String),
    #[error("audio output device error: {0}")]
    Device(String),
}

/// Renders and plays a solved composition in real time using a `.sf2` SoundFont via `rustysynth` + `cpal`.
pub fn play_composition(
    comp: &SolvedComposition,
    soundfont_path: &Path,
    instruments: GmInstrumentMap,
) -> Result<(), AudioError> {
    let midi_bytes = to_midi_bytes(comp, instruments)?;
    let mut sf_file = File::open(soundfont_path)?;
    let sound_font = Arc::new(
        SoundFont::new(&mut sf_file).map_err(|e| AudioError::SoundFont(format!("{e:?}")))?,
    );
    let midi_file = Arc::new(
        MidiFile::new(&mut Cursor::new(midi_bytes))
            .map_err(|e| AudioError::SoundFont(format!("{e:?}")))?,
    );

    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| AudioError::Device("no default audio output device found".into()))?;
    let config = device
        .default_output_config()
        .map_err(|e| AudioError::Device(e.to_string()))?;

    let sample_rate = config.sample_rate().0;
    let channels = config.channels() as usize;

    let settings = SynthesizerSettings::new(sample_rate as i32);
    let synthesizer = Synthesizer::new(&sound_font, &settings)
        .map_err(|e| AudioError::SoundFont(format!("{e:?}")))?;
    let mut sequencer = MidiFileSequencer::new(synthesizer);
    sequencer.play(&midi_file, false);

    let seq = Arc::new(Mutex::new(sequencer));
    let done = Arc::new(AtomicBool::new(false));
    let seq_cb = Arc::clone(&seq);
    let done_cb = Arc::clone(&done);

    let stream = device
        .build_output_stream(
            &config.into(),
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                let frames = data.len() / channels.max(1);
                let mut left = vec![0.0f32; frames];
                let mut right = vec![0.0f32; frames];

                if let Ok(mut s) = seq_cb.lock() {
                    s.render(&mut left, &mut right);
                    if s.end_of_sequence() {
                        done_cb.store(true, Ordering::Relaxed);
                    }
                }

                for i in 0..frames {
                    let base = i * channels;
                    if channels >= 2 {
                        data[base] = left[i];
                        data[base + 1] = right[i];
                        for ch in 2..channels {
                            data[base + ch] = 0.0;
                        }
                    } else if channels == 1 {
                        data[base] = 0.5 * (left[i] + right[i]);
                    }
                }
            },
            |err| eprintln!("audio stream error: {err}"),
            None,
        )
        .map_err(|e| AudioError::Device(e.to_string()))?;

    stream
        .play()
        .map_err(|e| AudioError::Device(e.to_string()))?;

    while !done.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(50));
    }
    // Brief tail for reverb/release decay
    std::thread::sleep(Duration::from_millis(600));
    Ok(())
}
