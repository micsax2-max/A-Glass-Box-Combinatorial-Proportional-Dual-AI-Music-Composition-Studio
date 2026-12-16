//! `WuerfelAiepEngine` — implements `aiep_core::AiEngine` for Wuerfel.

use std::fs;

use aiep_core::{
    AiEngine, EngineError, EngineInfo, ExportResult, InspectEnvelope, InspectRequest, NodeReport,
    RenderOptions,
};
use serde_json::{json, Value};
use wuerfel_engine::{
    create_counterpoint, create_variation, solve, Chord, FragmentLibrary, HarmonicFunction, Key,
    Mode, PieceTemplate, PitchClass, SolvedComposition, SolverConfig, StylePack, VoiceRole, PPQN,
};
use wuerfel_output::{work_to_midi_bytes, GmInstrumentMap};

use crate::spec::{
    apply_curve_name, parse_chord_quality, parse_counterpoint_kind, parse_mode, parse_pitch_class,
    parse_style, parse_time_sig, parse_variation_kind, resolve_modulation_key, template_for_style,
    SectionSpec, WuerfelCommand, WuerfelScene, SCHEMA,
};

#[derive(Clone)]
pub struct AiepSection {
    pub name: String,
    pub style: StylePack,
    pub library: FragmentLibrary,
    pub template: PieceTemplate,
    pub config: SolverConfig,
    pub composition: SolvedComposition,
}

impl AiepSection {
    fn from_spec(default_name: String, spec: &SectionSpec, default_seed: u64) -> Result<Self, EngineError> {
        let style = match spec.style.as_deref() {
            Some(s) => parse_style(s).map_err(EngineError::invalid)?,
            None => StylePack::Classical,
        };
        let tonic = match spec.key.as_deref() {
            Some(k) => parse_pitch_class(k).map_err(EngineError::invalid)?,
            None => PitchClass::C,
        };
        let mode = match spec.mode.as_deref() {
            Some(m) => parse_mode(m).map_err(EngineError::invalid)?,
            None => Mode::Major,
        };
        let key = Key::new(tonic, mode);
        let mut template = template_for_style(style, key, spec.bars);
        if let Some(ts) = spec.time_sig.as_deref() {
            template.time_signature = parse_time_sig(ts).map_err(EngineError::invalid)?;
        }
        if let Some(bpm) = spec.bpm {
            template.bpm = bpm.clamp(40, 220);
        }
        if let Some(curve) = spec.curve.as_deref() {
            apply_curve_name(&mut template, curve).map_err(EngineError::invalid)?;
        }
        if let Some(m) = &spec.modulate {
            let target_key = resolve_modulation_key(
                template.key,
                m.target.as_deref(),
                m.key.as_deref(),
                m.mode.as_deref(),
            )
            .map_err(EngineError::invalid)?;
            let bar_idx = m.bar.saturating_sub(1).clamp(1, template.bars.len().saturating_sub(1));
            template.apply_pivot_modulation(bar_idx, target_key);
        }

        let library = FragmentLibrary::for_style(style);
        let mut config = SolverConfig {
            seed: spec.seed.unwrap_or(default_seed),
            ..Default::default()
        };
        if let Some(temp) = spec.temperature {
            config.temperature = temp.clamp(0.0, 1.0);
        }
        let composition = solve(&template, &library, &config)
            .map_err(|e| EngineError::render(format!("solver failed: {e}")))?;

        Ok(Self {
            name: spec.name.clone().unwrap_or(default_name),
            style,
            library,
            template,
            config,
            composition,
        })
    }

    fn re_solve(&mut self) -> Result<(), EngineError> {
        self.composition = solve(&self.template, &self.library, &self.config)
            .map_err(|e| EngineError::render(format!("solver failed: {e}")))?;
        Ok(())
    }

    fn duration_seconds(&self) -> f64 {
        let bar_ticks = self.template.time_signature.bar_ticks() as f64;
        let total_quarters = (bar_ticks * self.template.bars.len() as f64) / PPQN as f64;
        total_quarters * 60.0 / self.template.bpm.max(20) as f64
    }
}

pub struct WuerfelAiepEngine {
    pub title: String,
    pub sections: Vec<AiepSection>,
    pub active_section: usize,
}

impl Default for WuerfelAiepEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl WuerfelAiepEngine {
    pub fn new() -> Self {
        let first = AiepSection::from_spec(
            "Section A".into(),
            &SectionSpec::default(),
            1787,
        )
        .expect("default Classical 8-bar section solves cleanly");
        Self {
            title: "Wuerfel Composition".into(),
            sections: vec![first],
            active_section: 0,
        }
    }

    fn active_mut(&mut self) -> &mut AiepSection {
        let idx = self.active_section.min(self.sections.len().saturating_sub(1));
        self.active_section = idx;
        &mut self.sections[idx]
    }

    fn next_section_label(&self) -> String {
        let letter = (b'A' + (self.sections.len() % 26) as u8) as char;
        format!("Section {letter}")
    }

    pub fn to_midi_bytes(&self) -> Result<Vec<u8>, EngineError> {
        let work: Vec<(&SolvedComposition, GmInstrumentMap)> = self
            .sections
            .iter()
            .map(|s| (&s.composition, GmInstrumentMap::for_style(s.style)))
            .collect();
        work_to_midi_bytes(&work).map_err(|e| EngineError::render(format!("MIDI export failed: {e}")))
    }
}

impl AiEngine for WuerfelAiepEngine {
    type Scene = WuerfelScene;
    type Command = WuerfelCommand;

    fn info(&self) -> EngineInfo {
        EngineInfo::new(
            "wuerfel-ai",
            "0.2.0",
            "music",
            "Wuerfel combinatorial & proportional symbolic music composition engine (AIEP v0.1)",
        )
        .with_formats(&["mid", "json"])
    }

    fn schema(&self) -> &'static str {
        SCHEMA
    }

    fn render_scene(
        &mut self,
        scene: WuerfelScene,
        opts: &RenderOptions,
    ) -> Result<InspectEnvelope, EngineError> {
        if let Some(t) = scene.title {
            self.title = t;
        }
        if !scene.sections.is_empty() {
            let mut built = Vec::with_capacity(scene.sections.len());
            for (i, sec) in scene.sections.iter().enumerate() {
                let letter = (b'A' + (i % 26) as u8) as char;
                let s = AiepSection::from_spec(
                    format!("Section {letter}"),
                    sec,
                    1787 + i as u64 * 101,
                )?;
                built.push(s);
            }
            self.sections = built;
            self.active_section = self.sections.len().saturating_sub(1);
        }
        for cmd in scene.ops {
            self.exec_command(cmd)?;
        }
        if let Some(out_path) = opts.output.as_deref() {
            self.export(out_path)?;
        }
        self.inspect(&InspectRequest::default())
    }

    fn exec_command(&mut self, cmd: WuerfelCommand) -> Result<Value, EngineError> {
        match cmd {
            WuerfelCommand::Compose {
                style,
                key,
                mode,
                time_sig,
                bpm,
                bars,
                curve,
                seed,
                temperature,
            } => {
                let cur_name = self.sections[self.active_section].name.clone();
                let cur_seed = self.sections[self.active_section].config.seed;
                let spec = SectionSpec {
                    name: Some(cur_name),
                    style,
                    key,
                    mode,
                    time_sig,
                    bpm,
                    bars,
                    curve,
                    seed: seed.or(Some(cur_seed)),
                    temperature,
                    modulate: None,
                };
                let sec = AiepSection::from_spec("Section A".into(), &spec, cur_seed)?;
                self.sections[self.active_section] = sec;
                let s = &self.sections[self.active_section];
                Ok(json!({
                    "ok": true,
                    "action": "compose",
                    "section": s.name,
                    "style": format!("{:?}", s.style),
                    "key": format!("{} {:?}", s.template.key.tonic, s.template.key.mode),
                    "time_sig": s.template.time_signature.to_string(),
                    "bpm": s.template.bpm,
                    "bars": s.template.bars.len(),
                    "cost": s.composition.total_cost,
                }))
            }

            WuerfelCommand::AddSection {
                name,
                style,
                key,
                mode,
                time_sig,
                bpm,
                bars,
                curve,
                seed,
            } => {
                let label = name.unwrap_or_else(|| self.next_section_label());
                let cur = &self.sections[self.active_section];
                let fallback_seed = cur.config.seed.wrapping_add(137);
                let spec = SectionSpec {
                    name: Some(label.clone()),
                    style: style.or_else(|| Some(format!("{:?}", cur.style).to_ascii_lowercase())),
                    key: key.or_else(|| Some(cur.template.key.tonic.to_string())),
                    mode,
                    time_sig,
                    bpm,
                    bars,
                    curve,
                    seed,
                    temperature: None,
                    modulate: None,
                };
                let sec = AiepSection::from_spec(label, &spec, fallback_seed)?;
                self.sections.push(sec);
                self.active_section = self.sections.len() - 1;
                Ok(json!({
                    "ok": true,
                    "action": "add_section",
                    "section_index": self.active_section + 1,
                    "total_sections": self.sections.len(),
                }))
            }

            WuerfelCommand::DuplicateSection => {
                let mut dup = self.sections[self.active_section].clone();
                dup.name = format!("{}'", dup.name);
                dup.config.seed = dup.config.seed.wrapping_add(7919);
                if dup.config.temperature < 0.15 {
                    dup.config.temperature = 0.25;
                }
                dup.re_solve()?;
                self.sections.push(dup);
                self.active_section = self.sections.len() - 1;
                Ok(json!({
                    "ok": true,
                    "action": "duplicate_section",
                    "section": self.sections[self.active_section].name,
                    "total_sections": self.sections.len(),
                }))
            }

            WuerfelCommand::SelectSection { index } => {
                let idx = index.saturating_sub(1);
                if idx >= self.sections.len() {
                    return Err(EngineError::not_found(format!(
                        "section {index} out of range (1..={})",
                        self.sections.len()
                    )));
                }
                self.active_section = idx;
                Ok(json!({
                    "ok": true,
                    "action": "select_section",
                    "section_index": idx + 1,
                    "section": self.sections[idx].name,
                }))
            }

            WuerfelCommand::SetStyle { style } => {
                let st = parse_style(&style).map_err(EngineError::invalid)?;
                let sec = self.active_mut();
                sec.style = st;
                sec.library = FragmentLibrary::for_style(st);
                let prev_ts = sec.template.time_signature;
                let prev_bpm = sec.template.bpm;
                sec.template = template_for_style(st, sec.template.key, None);
                sec.template.time_signature = prev_ts;
                sec.template.bpm = prev_bpm;
                sec.re_solve()?;
                Ok(json!({ "ok": true, "action": "set_style", "style": format!("{:?}", st) }))
            }

            WuerfelCommand::SetKey { key, mode } => {
                let tonic = parse_pitch_class(&key).map_err(EngineError::invalid)?;
                let sec = self.active_mut();
                let m = match mode.as_deref() {
                    Some(ms) => parse_mode(ms).map_err(EngineError::invalid)?,
                    None => sec.template.key.mode,
                };
                sec.template.key = Key::new(tonic, m);
                sec.re_solve()?;
                Ok(json!({
                    "ok": true,
                    "action": "set_key",
                    "key": format!("{} {:?}", tonic, m),
                }))
            }

            WuerfelCommand::SetTempo { bpm } => {
                let clamped = bpm.clamp(40, 220);
                let sec = self.active_mut();
                sec.template.bpm = clamped;
                sec.composition.template.bpm = clamped;
                Ok(json!({ "ok": true, "action": "set_tempo", "bpm": clamped }))
            }

            WuerfelCommand::SetTimeSig { time_sig } => {
                let ts = parse_time_sig(&time_sig).map_err(EngineError::invalid)?;
                let sec = self.active_mut();
                sec.template.time_signature = ts;
                sec.re_solve()?;
                Ok(json!({ "ok": true, "action": "set_time_sig", "time_sig": ts.to_string() }))
            }

            WuerfelCommand::SetCurve { curve } => {
                let sec = self.active_mut();
                apply_curve_name(&mut sec.template, &curve).map_err(EngineError::invalid)?;
                sec.re_solve()?;
                Ok(json!({ "ok": true, "action": "set_curve", "curve": curve }))
            }

            WuerfelCommand::SetTemperature { temperature } => {
                let t = temperature.clamp(0.0, 1.0);
                let sec = self.active_mut();
                sec.config.temperature = t;
                sec.re_solve()?;
                Ok(json!({ "ok": true, "action": "set_temperature", "temperature": t }))
            }

            WuerfelCommand::Modulate {
                bar,
                target,
                key,
                mode,
            } => {
                let sec = self.active_mut();
                let target_key = resolve_modulation_key(
                    sec.template.key,
                    target.as_deref(),
                    key.as_deref(),
                    mode.as_deref(),
                )
                .map_err(EngineError::invalid)?;
                let bar_idx = bar
                    .saturating_sub(1)
                    .clamp(1, sec.template.bars.len().saturating_sub(1));
                sec.template.apply_pivot_modulation(bar_idx, target_key);
                sec.re_solve()?;
                Ok(json!({
                    "ok": true,
                    "action": "modulate",
                    "bar": bar_idx + 1,
                    "target_key": format!("{} {:?}", target_key.tonic, target_key.mode),
                }))
            }

            WuerfelCommand::AddVariation { kind } => {
                let vk = parse_variation_kind(&kind).map_err(EngineError::invalid)?;
                let cur = &self.sections[self.active_section];
                let (var_tpl, var_comp) =
                    create_variation(&cur.composition, &cur.library, &cur.config, vk)
                        .map_err(|e| EngineError::render(format!("variation failed: {e}")))?;
                let new_sec = AiepSection {
                    name: format!("{} ({})", cur.name, vk.short_tag()),
                    style: cur.style,
                    library: cur.library.clone(),
                    template: var_tpl,
                    config: cur.config.clone(),
                    composition: var_comp,
                };
                self.sections.push(new_sec);
                self.active_section = self.sections.len() - 1;
                Ok(json!({
                    "ok": true,
                    "action": "add_variation",
                    "kind": format!("{:?}", vk),
                    "section": self.sections[self.active_section].name,
                    "total_sections": self.sections.len(),
                }))
            }

            WuerfelCommand::AddCounterpoint { kind } => {
                let ck = parse_counterpoint_kind(&kind).map_err(EngineError::invalid)?;
                let cur = &self.sections[self.active_section];
                let (cp_tpl, cp_comp) = create_counterpoint(&cur.composition, ck);
                let new_sec = AiepSection {
                    name: format!("{} ({})", cur.name, ck.short_name()),
                    style: cur.style,
                    library: cur.library.clone(),
                    template: cp_tpl,
                    config: cur.config.clone(),
                    composition: cp_comp,
                };
                self.sections.push(new_sec);
                self.active_section = self.sections.len() - 1;
                Ok(json!({
                    "ok": true,
                    "action": "add_counterpoint",
                    "kind": format!("{:?}", ck),
                    "section": self.sections[self.active_section].name,
                    "total_sections": self.sections.len(),
                }))
            }

            WuerfelCommand::SetChord {
                bar,
                degree,
                quality,
            } => {
                let sec = self.active_mut();
                let bar_idx = bar.saturating_sub(1);
                if bar_idx >= sec.template.bars.len() {
                    return Err(EngineError::invalid(format!(
                        "bar {bar} out of range (1..={})",
                        sec.template.bars.len()
                    )));
                }
                let deg0 = degree.saturating_sub(1) % 7;
                let eff_key = sec.template.effective_key(bar_idx);
                let chord = match quality.as_deref() {
                    Some(q) => Chord::new(deg0, parse_chord_quality(q).map_err(EngineError::invalid)?),
                    None => eff_key.diatonic_triad(deg0),
                };
                let func = match deg0 {
                    0 | 2 | 5 => HarmonicFunction::Tonic,
                    1 | 3 => HarmonicFunction::Predominant,
                    _ => HarmonicFunction::Dominant,
                };
                sec.template.bars[bar_idx].chord = chord;
                sec.template.bars[bar_idx].function = func;
                sec.re_solve()?;
                Ok(json!({
                    "ok": true,
                    "action": "set_chord",
                    "bar": bar_idx + 1,
                    "degree": deg0 + 1,
                }))
            }

            WuerfelCommand::Reroll { temperature, seed } => {
                let sec = self.active_mut();
                sec.config.seed = seed.unwrap_or_else(|| {
                    sec.config
                        .seed
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407)
                        % 999_999
                });
                if let Some(t) = temperature {
                    sec.config.temperature = t.clamp(0.0, 1.0);
                } else if sec.config.temperature < 0.05 {
                    sec.config.temperature = 0.25;
                }
                sec.re_solve()?;
                Ok(json!({
                    "ok": true,
                    "action": "reroll",
                    "seed": sec.config.seed,
                    "cost": sec.composition.total_cost,
                }))
            }

            WuerfelCommand::GeneratePianoMelody {
                temperature,
                ornament_density,
                dynamic_phrasing,
            } => {
                let gen = crate::piano_ai::WuerfelPianoGenerator::load_default()
                    .map_err(EngineError::not_found)?;
                let sec = self.active_mut();
                let opts = crate::piano_ai::PianoGenOptions {
                    temperature: temperature.unwrap_or(0.60),
                    ornament_density: ornament_density.unwrap_or(0.45),
                    dynamic_phrasing: dynamic_phrasing.unwrap_or(true),
                };
                let bars = gen.generate_melody_bars(&sec.template, Some(&sec.composition), opts);
                let total_notes: usize = bars.iter().map(|b| b.len()).sum();
                if let Some(mel_track) = sec.composition.tracks.get_mut(&VoiceRole::Melody) {
                    for (bar_slot, new_notes) in mel_track.iter_mut().zip(bars.into_iter()) {
                        bar_slot.fragment_id = "ai_piano_10m".into();
                        bar_slot.notes = new_notes;
                    }
                }
                if opts.dynamic_phrasing {
                    crate::piano_ai::apply_dynamic_phrasing(&mut sec.composition);
                }
                Ok(json!({
                    "ok": true,
                    "action": "generate_piano_melody",
                    "model": gen.model_name,
                    "ornament_density": opts.ornament_density,
                    "dynamic_phrasing": opts.dynamic_phrasing,
                    "notes_generated": total_notes,
                }))
            }
        }
    }

    fn inspect(&self, _req: &InspectRequest) -> Result<InspectEnvelope, EngineError> {
        let mut nodes = Vec::with_capacity(self.sections.len());
        let mut warnings = Vec::new();
        let mut cursor_s = 0.0f64;
        let mut total_bars = 0usize;
        let mut total_notes = 0usize;

        for (idx, sec) in self.sections.iter().enumerate() {
            let dur = sec.duration_seconds();
            let bars = sec.template.bars.len();
            total_bars += bars;

            let mut sec_notes = 0usize;
            for role in [VoiceRole::Melody, VoiceRole::Accompaniment, VoiceRole::Bass] {
                if let Some(track) = sec.composition.tracks.get(&role) {
                    sec_notes += track.iter().map(|b| b.notes.len()).sum::<usize>();
                }
            }
            total_notes += sec_notes;

            let mel = &sec.composition.tracks[&VoiceRole::Melody];
            let bas = &sec.composition.tracks[&VoiceRole::Bass];
            let peak_tension = mel
                .iter()
                .map(|b| b.actual_tension)
                .fold(0.0f32, f32::max);
            for (m, b) in mel.iter().zip(bas.iter()) {
                if let (Some(m_min), Some(b_max)) = (m.min_midi(), b.max_midi()) {
                    if m_min < b_max {
                        warnings.push(format!(
                            "{} bar {}: voice crossing (melody {m_min} < bass {b_max})",
                            sec.name,
                            m.bar_index + 1
                        ));
                    }
                }
            }

            nodes.push(NodeReport {
                id: sec.name.clone(),
                kind: "section".into(),
                visible: true,
                bounds: Some(vec![
                    (cursor_s * 100.0).round() / 100.0,
                    ((cursor_s + dur) * 100.0).round() / 100.0,
                ]),
                metrics: json!({
                    "active": idx == self.active_section,
                    "style": format!("{:?}", sec.style),
                    "key": format!("{} {:?}", sec.template.key.tonic, sec.template.key.mode),
                    "time_sig": sec.template.time_signature.to_string(),
                    "bpm": sec.template.bpm,
                    "bars": bars,
                    "notes": sec_notes,
                    "peak_tension": (peak_tension * 100.0).round() / 100.0,
                    "solver_cost": (sec.composition.total_cost * 100.0).round() / 100.0,
                }),
            });
            cursor_s += dur;
        }

        Ok(InspectEnvelope {
            domain: "music".into(),
            summary: json!({
                "title": self.title,
                "sections": self.sections.len(),
                "active_section": self.active_section + 1,
                "total_bars": total_bars,
                "total_notes": total_notes,
                "duration_s": (cursor_s * 100.0).round() / 100.0,
            }),
            nodes,
            warnings,
            preview_path: None,
        })
    }

    fn export(&self, path: &str) -> Result<ExportResult, EngineError> {
        if path.ends_with(".json") {
            let env = self.inspect(&InspectRequest::default())?;
            let text = serde_json::to_string_pretty(&env)
                .map_err(|e| EngineError::render(e.to_string()))?;
            fs::write(path, text).map_err(|e| EngineError::io(e.to_string()))?;
            return Ok(ExportResult {
                path: path.into(),
                meta: json!({ "format": "json" }),
            });
        }

        let bytes = self.to_midi_bytes()?;
        fs::write(path, &bytes).map_err(|e| EngineError::io(e.to_string()))?;
        Ok(ExportResult {
            path: path.into(),
            meta: json!({
                "format": "mid",
                "bytes": bytes.len(),
                "sections": self.sections.len(),
            }),
        })
    }
}
