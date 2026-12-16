//! `wuerfel-ai` — AIEP v0.1 music composition engine + inbuilt `micro-ai` natural-language compiler.

use std::path::Path;

use wuerfel_aiep::bridge::run_ai_subcommand;
use wuerfel_aiep::dataset::generate_wuerfel_dataset;
use wuerfel_aiep::midi_miner::mine_piano_corpus;
use wuerfel_aiep::WuerfelAiepEngine;

fn flag_val<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].as_str())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 2 && args[1] == "ai" {
        if let Err(e) = run_ai_subcommand(&args[2..]) {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
        return;
    }

    if args.len() >= 2 && args[1] == "gen-data" {
        let out = flag_val(&args[2..], "--out").unwrap_or("wuerfel_train.tsv");
        let count: usize = flag_val(&args[2..], "--count")
            .and_then(|s| s.parse().ok())
            .unwrap_or(25_000);
        let seed: u64 = flag_val(&args[2..], "--seed")
            .and_then(|s| s.parse().ok())
            .unwrap_or(1787);

        let pairs = generate_wuerfel_dataset(count, seed);
        micro_ai::dataset::save_tsv(out, &pairs).expect("failed to write training TSV");
        println!("Generated {} Wuerfel AIEP prompt->JSON pairs in {}", pairs.len(), out);

        if let Some(val_out) = flag_val(&args[2..], "--val-out") {
            let val_count: usize = flag_val(&args[2..], "--val-count")
                .and_then(|s| s.parse().ok())
                .unwrap_or(400);
            let val_pairs = generate_wuerfel_dataset(val_count, seed.wrapping_add(0x9E37_79B9));
            micro_ai::dataset::save_tsv(val_out, &val_pairs)
                .expect("failed to write validation TSV");
            println!(
                "Generated {} held-out validation pairs in {}",
                val_pairs.len(),
                val_out
            );
        }
        return;
    }

    if args.len() >= 2 && args[1] == "mine-midi" {
        let midi_dir = flag_val(&args[2..], "--midi-dir").unwrap_or("midi_corpus");
        let maestro_out = flag_val(&args[2..], "--maestro-out").unwrap_or("library/maestro.json");
        let train_out = flag_val(&args[2..], "--train-out").unwrap_or("models/piano_train.tsv");
        let val_out = flag_val(&args[2..], "--val-out").unwrap_or("models/piano_val.tsv");
        let max_train: usize = flag_val(&args[2..], "--max-train")
            .and_then(|s| s.parse().ok())
            .unwrap_or(50_000);
        let val_count: usize = flag_val(&args[2..], "--val-count")
            .and_then(|s| s.parse().ok())
            .unwrap_or(400);

        match mine_piano_corpus(
            Path::new(midi_dir),
            Path::new(maestro_out),
            Path::new(train_out),
            Path::new(val_out),
            max_train,
            val_count,
        ) {
            Ok(s) => {
                println!(
                    "Mined {}/{} Piano-e-Competition MIDI files -> {} Maestro DNA fragments ({}), {} train phrase pairs ({}), {} val pairs ({})",
                    s.files_parsed,
                    s.files_scanned,
                    s.maestro_fragments,
                    maestro_out,
                    s.train_pairs,
                    train_out,
                    s.val_pairs,
                    val_out
                );
            }
            Err(e) => {
                eprintln!("mine-midi failed: {e}");
                std::process::exit(1);
            }
        }
        return;
    }

    let engine = WuerfelAiepEngine::new();
    aiep_core::run_cli(engine);
}

#[cfg(test)]
mod tests {
    use super::*;
    use wuerfel_aiep::WuerfelCommand;

    #[test]
    fn passes_aiep_v01_conformance_suite() {
        let sample_scene = r#"{
            "title": "Impressionist Waltz",
            "sections": [
                {
                    "name": "Section A",
                    "style": "debussy",
                    "key": "F#",
                    "mode": "lydian",
                    "time_sig": "3/4",
                    "bpm": 88,
                    "bars": 12,
                    "curve": "golden_ratio",
                    "modulate": { "bar": 7, "target": "dominant" }
                }
            ],
            "ops": [
                { "cmd": "add_variation", "kind": "ornamented" }
            ]
        }"#;

        let sample_cmd = r#"{"cmd":"add_counterpoint","kind":"fugue_3_voice"}"#;

        let mut eng = WuerfelAiepEngine::new();
        aiep_core::conformance::verify_engine(&mut eng, sample_scene, sample_cmd)
            .expect("wuerfel-ai must pass AIEP v0.1 conformance suite");
    }

    #[test]
    fn generated_dataset_parses_100_percent_as_valid_wuerfel_commands() {
        let pairs = generate_wuerfel_dataset(500, 42);
        assert_eq!(pairs.len(), 500);
        for (prompt, json_str) in &pairs {
            assert!(!prompt.trim().is_empty());
            let parsed: Result<WuerfelCommand, _> = serde_json::from_str(json_str);
            assert!(
                parsed.is_ok(),
                "invalid command JSON for prompt '{prompt}': {json_str} -> {:?}",
                parsed.err()
            );
        }
    }
}
