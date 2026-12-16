use crate::audio::{AudioPlayer, Sf2PresetInfo};
use crate::hookpad::{draw_hookpad_panel, EditorTab, GridSnap, HookpadAction, IdeaSketcher};
use crate::matrix::{draw_combinatorial_matrix, draw_tension_sparkline, MatrixAction};
use egui::{Color32, RichText};
use wuerfel_engine::{
    create_counterpoint, create_variation, solve, Chord, CounterpointKind, FragmentLibrary,
    HarmonicFunction, Key, Mode, PieceTemplate, PitchClass, SolvedComposition, SolverConfig,
    StylePack, TensionCurve, Tick, TimeSignature, VariationKind, VoiceRole, PPQN,
};
use wuerfel_output::{
    to_midi_bytes_with_expression, work_to_midi_bytes_with_expression, GmInstrumentMap,
    MidiExpression,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormChoice {
    Maestro16,
    Fusion16,
    Classical8,
    Fibonacci16,
    Bach12,
    Beethoven16,
    Chopin16,
    Mendelssohn16,
    Debussy16,
    Tchaikovsky16,
    Puccini16,
    Romantic16,
    Baroque12,
    Jazz12,
    Ambient16,
}

impl FormChoice {
    fn label(self) -> &'static str {
        match self {
            Self::Maestro16 => "Concert Piano (Maestro 16-Bar)",
            Self::Fusion16 => "All-Styles Fusion 16-Bar",
            Self::Classical8 => "Classical 8-Bar",
            Self::Fibonacci16 => "Fibonacci 16-Bar (3+5+8)",
            Self::Bach12 => "Bach 12-Bar Invention",
            Self::Beethoven16 => "Beethoven 16-Bar Symphonic",
            Self::Chopin16 => "Chopin 16-Bar Nocturne",
            Self::Mendelssohn16 => "Mendelssohn 16-Bar Song",
            Self::Debussy16 => "Debussy 16-Bar Impression",
            Self::Tchaikovsky16 => "Tchaikovsky 16-Bar Waltz (3/4)",
            Self::Puccini16 => "Puccini 16-Bar Opera Aria",
            Self::Romantic16 => "Romantic 16-Bar Nocturne",
            Self::Baroque12 => "Baroque 12-Bar Sequence",
            Self::Jazz12 => "Jazz/Modal 12-Bar",
            Self::Ambient16 => "Ambient 16-Bar Drift",
        }
    }

    fn for_style(style: StylePack) -> Self {
        match style {
            StylePack::Maestro => Self::Maestro16,
            StylePack::Fusion => Self::Fusion16,
            StylePack::Classical => Self::Classical8,
            StylePack::Bach => Self::Bach12,
            StylePack::Beethoven => Self::Beethoven16,
            StylePack::Chopin => Self::Chopin16,
            StylePack::Mendelssohn => Self::Mendelssohn16,
            StylePack::Debussy => Self::Debussy16,
            StylePack::Tchaikovsky => Self::Tchaikovsky16,
            StylePack::Puccini => Self::Puccini16,
            StylePack::Romantic => Self::Romantic16,
            StylePack::Baroque => Self::Baroque12,
            StylePack::Jazz => Self::Jazz12,
            StylePack::Ambient => Self::Ambient16,
        }
    }

    fn build_template(self, key: Key) -> PieceTemplate {
        match self {
            Self::Maestro16 => PieceTemplate::maestro_concert_16_bar(key),
            Self::Fusion16 => PieceTemplate::fusion_16_bar(key),
            Self::Classical8 => PieceTemplate::classical_8_bar(key),
            Self::Fibonacci16 => PieceTemplate::fibonacci_16_bar(key),
            Self::Bach12 => PieceTemplate::bach_invention_12_bar(key),
            Self::Beethoven16 => PieceTemplate::beethoven_symphonic_16_bar(key),
            Self::Chopin16 => PieceTemplate::chopin_nocturne_16_bar(key),
            Self::Mendelssohn16 => PieceTemplate::mendelssohn_song_16_bar(key),
            Self::Debussy16 => PieceTemplate::debussy_impression_16_bar(key),
            Self::Tchaikovsky16 => PieceTemplate::tchaikovsky_dance_16_bar(key),
            Self::Puccini16 => PieceTemplate::puccini_aria_16_bar(key),
            Self::Romantic16 => PieceTemplate::romantic_16_bar(key),
            Self::Baroque12 => PieceTemplate::baroque_12_bar(key),
            Self::Jazz12 => PieceTemplate::jazz_12_bar(key),
            Self::Ambient16 => PieceTemplate::ambient_16_bar(key),
        }
    }
}

#[derive(Clone)]
struct SectionState {
    name: String,
    style: StylePack,
    form: FormChoice,
    tonic: PitchClass,
    mode: Mode,
    time_signature: TimeSignature,
    golden_ratio_enabled: bool,
    library: FragmentLibrary,
    template: PieceTemplate,
    config: SolverConfig,
    composition: SolvedComposition,
    selected_bar: usize,
}

impl SectionState {
    fn new(
        name: String,
        style: StylePack,
        form: FormChoice,
        key: Key,
        time_signature: TimeSignature,
        seed: u64,
    ) -> Self {
        let library = FragmentLibrary::for_style(style);
        let mut template = form.build_template(key);
        template.time_signature = time_signature;
        let config = SolverConfig {
            seed,
            ..Default::default()
        };
        let composition = solve(&template, &library, &config).expect("section solve succeeds");
        Self {
            name,
            style,
            form,
            tonic: key.tonic,
            mode: key.mode,
            time_signature,
            golden_ratio_enabled: true,
            library,
            template,
            config,
            composition,
            selected_bar: 0,
        }
    }

    fn apply_curve_toggle(&mut self) {
        if self.golden_ratio_enabled {
            let fresh = self.form.build_template(self.template.key);
            self.template.curve = fresh.curve;
        } else {
            self.template.curve = TensionCurve::Custom {
                points: vec![(0.0, 0.50), (1.0, 0.50)],
            };
        }
    }

    fn rebuild_template(&mut self) -> String {
        let key = Key::new(self.tonic, self.mode);
        self.template = self.form.build_template(key);
        self.template.time_signature = self.time_signature;
        self.apply_curve_toggle();
        self.selected_bar = self
            .selected_bar
            .min(self.template.bars.len().saturating_sub(1));
        self.re_solve()
    }

    fn re_solve(&mut self) -> String {
        match solve(&self.template, &self.library, &self.config) {
            Ok(comp) => {
                let msg = format!(
                    "{}: solved (seed {}, cost {:.2}, {} glue edits)",
                    self.name, comp.seed, comp.total_cost, comp.glue_edits
                );
                self.composition = comp;
                msg
            }
            Err(e) => format!("Solver warning: {e}"),
        }
    }

    fn roll_dice(&mut self) -> String {
        self.config.seed = self
            .config
            .seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407)
            % 999_999;
        if self.config.temperature < 0.05 {
            self.config.temperature = 0.25;
        }
        self.re_solve()
    }
}

pub struct WuerfelApp {
    sections: Vec<SectionState>,
    active_section: usize,
    playing_full_work: bool,
    show_weights: bool,
    show_help: bool,
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    show_sf2: bool,
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    sf2_names: [String; 3],
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    sf2_presets: [Vec<Sf2PresetInfo>; 3],
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    sf2_selected: [usize; 3],
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    sf2_volumes: [f32; 3],

    editor_tab: EditorTab,
    edit_voice: VoiceRole,
    output_snap: GridSnap,
    brush_ticks: Tick,
    output_dotted: bool,
    sketcher: IdeaSketcher,

    audio: AudioPlayer,
    status_msg: String,

    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    ai_compiler: Option<wuerfel_aiep::WuerfelAiCompiler>,
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    ai_load_error: Option<String>,
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    ai_prompt: String,
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    ai_last_json: String,
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    piano_ai: Option<wuerfel_aiep::WuerfelPianoGenerator>,
    ornament_density: f32,
    dynamic_phrasing: bool,
    sustain_pedal: bool,
    rubato_amount: f32,
    mozart_icon: Option<egui::TextureHandle>,
}

const MOZART_ICON_PNG: &[u8] = include_bytes!("../../../android/icon_master_512.png");

impl WuerfelApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mozart_icon = eframe::icon_data::from_png_bytes(MOZART_ICON_PNG)
            .ok()
            .map(|icon| {
                let img = egui::ColorImage::from_rgba_unmultiplied(
                    [icon.width as usize, icon.height as usize],
                    &icon.rgba,
                );
                cc.egui_ctx
                    .load_texture("mozart_figurehead", img, egui::TextureOptions::LINEAR)
            });
        let first = SectionState::new(
            "Section A".to_string(),
            StylePack::Classical,
            FormChoice::Classical8,
            Key::new(PitchClass::C, Mode::Major),
            TimeSignature::FOUR_FOUR,
            1787,
        );
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
        let (ai_compiler, ai_load_error) = match wuerfel_aiep::WuerfelAiCompiler::load_default() {
            Ok(c) => (Some(c), None),
            Err(e) => (None, Some(e)),
        };

        let mut app = Self {
            sections: vec![first],
            active_section: 0,
            playing_full_work: false,
            show_weights: false,
            show_help: false,
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
            show_sf2: false,
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
            sf2_names: ["Built-in".into(), "Built-in".into(), "Built-in".into()],
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
            sf2_presets: [Vec::new(), Vec::new(), Vec::new()],
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
            sf2_selected: [0, 0, 0],
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
            sf2_volumes: [0.95, 0.70, 0.85],
            editor_tab: EditorTab::EditOutput,
            edit_voice: VoiceRole::Melody,
            output_snap: GridSnap::Sixteenth,
            brush_ticks: PPQN,
            output_dotted: false,
            sketcher: IdeaSketcher::default(),
            audio: AudioPlayer::new(),
            status_msg:
                "Ready — craft Section A, use the AI Prompt Bar, or load a .sf2 SoundFont."
                    .into(),
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
            ai_compiler,
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
            ai_load_error,
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
            ai_prompt: String::new(),
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
            ai_last_json: String::new(),
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
            piano_ai: wuerfel_aiep::WuerfelPianoGenerator::load_default().ok(),
            ornament_density: 0.45,
            dynamic_phrasing: true,
            sustain_pedal: true,
            rubato_amount: 0.35,
            mozart_icon,
        };
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
        app.autoload_default_sf2();
        app
    }

    fn current(&self) -> &SectionState {
        &self.sections[self.active_section]
    }

    fn current_mut(&mut self) -> &mut SectionState {
        &mut self.sections[self.active_section]
    }

    fn sync_sketcher_bar_ticks(&mut self) {
        let bar_ticks = self.current().time_signature.bar_ticks();
        self.sketcher.set_bar_ticks(bar_ticks);
    }

    fn add_new_section(&mut self) {
        let idx = self.sections.len();
        let letter = (b'A' + (idx as u8 % 26)) as char;
        let name = format!("Section {letter}");

        let prev = self.sections.last().unwrap().clone();
        // Musical default: Section B contrasts in the Dominant key; Section C returns to Section A's home key
        let next_key = if idx == 1 {
            prev.template.key.dominant_key()
        } else if idx == 2 {
            self.sections[0].template.key
        } else {
            prev.template.key.relative_key()
        };
        let next_seed = prev.config.seed.wrapping_add(137 * (idx as u64 + 1)) % 999_999;

        let new_sec = SectionState::new(
            name.clone(),
            prev.style,
            prev.form,
            next_key,
            prev.time_signature,
            next_seed,
        );
        self.sections.push(new_sec);
        self.active_section = self.sections.len() - 1;
        self.sync_sketcher_bar_ticks();
        self.status_msg = format!(
            "Added {name} in {} {:?} ({} sections total).",
            next_key.tonic,
            next_key.mode,
            self.sections.len()
        );
    }

    fn duplicate_active_section(&mut self) {
        let mut dup = self.current().clone();
        dup.name = format!("{}'", dup.name);
        let insert_at = self.active_section + 1;
        let dup_name = dup.name.clone();
        self.sections.insert(insert_at, dup);
        self.active_section = insert_at;
        self.sync_sketcher_bar_ticks();
        self.status_msg = format!(
            "Duplicated as {dup_name} ({} sections total).",
            self.sections.len()
        );
    }

    fn add_variation_from_active(&mut self, kind: VariationKind) {
        let base = self.current().clone();
        match create_variation(&base.composition, &base.library, &base.config, kind) {
            Ok((var_tpl, var_comp)) => {
                let var_num = self.sections.len();
                let name = format!("Var {var_num}: {}", kind.short_tag());
                let new_sec = SectionState {
                    name: name.clone(),
                    style: base.style,
                    form: base.form,
                    tonic: var_tpl.key.tonic,
                    mode: var_tpl.key.mode,
                    time_signature: var_tpl.time_signature,
                    golden_ratio_enabled: base.golden_ratio_enabled,
                    library: base.library,
                    template: var_tpl,
                    config: base.config,
                    composition: var_comp,
                    selected_bar: 0,
                };
                let insert_at = self.active_section + 1;
                self.sections.insert(insert_at, new_sec);
                self.active_section = insert_at;
                self.sync_sketcher_bar_ticks();
                self.status_msg = format!(
                    "Created {} from '{}' ({} sections total).",
                    name,
                    base.name,
                    self.sections.len()
                );
            }
            Err(e) => {
                self.status_msg = format!("Variation failed: {e}");
            }
        }
    }

    fn add_counterpoint_from_active(&mut self, kind: CounterpointKind) {
        let base = self.current().clone();
        let (cp_tpl, cp_comp) = create_counterpoint(&base.composition, kind);
        let name = kind.short_name().to_string();
        let new_sec = SectionState {
            name: name.clone(),
            style: StylePack::Baroque,
            form: FormChoice::Baroque12,
            tonic: cp_tpl.key.tonic,
            mode: cp_tpl.key.mode,
            time_signature: cp_tpl.time_signature,
            golden_ratio_enabled: base.golden_ratio_enabled,
            library: FragmentLibrary::for_style(StylePack::Baroque),
            template: cp_tpl,
            config: base.config,
            composition: cp_comp,
            selected_bar: 0,
        };
        let insert_at = self.active_section + 1;
        self.sections.insert(insert_at, new_sec);
        self.active_section = insert_at;
        self.sync_sketcher_bar_ticks();
        self.status_msg = format!(
            "Generated {} from '{}' ({} sections total).",
            name,
            base.name,
            self.sections.len()
        );
    }

    fn play_active_section(&mut self) {
        self.playing_full_work = false;
        let comp = self.current().composition.clone();
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
        self.audio.play_work_with_pedal(&[&comp], self.sustain_pedal);
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        self.audio.play(&comp);
    }

    fn play_full_work(&mut self) {
        self.playing_full_work = true;
        let refs: Vec<&SolvedComposition> =
            self.sections.iter().map(|s| &s.composition).collect();
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
        self.audio.play_work_with_pedal(&refs, self.sustain_pedal);
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        self.audio.play_work(&refs);
        let total_bars: usize = self.sections.iter().map(|s| s.template.bars.len()).sum();
        self.status_msg = format!(
            "Playing full work ({} sections, {total_bars} bars)...",
            self.sections.len()
        );
    }

    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    fn autoload_default_sf2(&mut self) {
        let dirs = [
            std::path::PathBuf::from("soundfonts"),
            std::path::PathBuf::from("../soundfonts"),
        ];
        for dir in &dirs {
            if let Ok(entries) = std::fs::read_dir(dir) {
                let mut sf2s: Vec<std::path::PathBuf> = entries
                    .filter_map(|e| e.ok().map(|x| x.path()))
                    .filter(|p| {
                        p.extension()
                            .and_then(|s| s.to_str())
                            .map(|ext| ext.eq_ignore_ascii_case("sf2"))
                            .unwrap_or(false)
                    })
                    .collect();
                sf2s.sort();
                if let Some(first) = sf2s.first() {
                    self.load_sf2_into_all(first);
                    return;
                }
            }
        }
    }

    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    fn pick_sf2_file_dialog() -> Option<std::path::PathBuf> {
        #[cfg(target_os = "macos")]
        {
            let script = r#"POSIX path of (choose file with prompt "Choose a SoundFont (.sf2) file" of type {"sf2", "SF2"})"#;
            if let Ok(out) = std::process::Command::new("osascript")
                .args(["-e", script])
                .output()
            {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if !s.is_empty() {
                        return Some(std::path::PathBuf::from(s));
                    }
                }
            }
            None
        }
        #[cfg(target_os = "linux")]
        {
            if let Ok(out) = std::process::Command::new("zenity")
                .args([
                    "--file-selection",
                    "--title=Choose a SoundFont (.sf2) file",
                    "--file-filter=SoundFont (*.sf2) | *.sf2 *.SF2",
                ])
                .output()
            {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if !s.is_empty() {
                        return Some(std::path::PathBuf::from(s));
                    }
                }
            }
            None
        }
        #[cfg(target_os = "windows")]
        {
            let ps = r#"Add-Type -AssemblyName System.Windows.Forms; $f = New-Object System.Windows.Forms.OpenFileDialog; $f.Filter = 'SoundFont (*.sf2)|*.sf2'; if ($f.ShowDialog() -eq 'OK') { $f.FileName }"#;
            if let Ok(out) = std::process::Command::new("powershell")
                .args(["-NoProfile", "-Command", ps])
                .output()
            {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if !s.is_empty() {
                        return Some(std::path::PathBuf::from(s));
                    }
                }
            }
            None
        }
    }

    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    fn load_sf2_into_slot(&mut self, slot: usize, path: &std::path::Path) {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("custom.sf2")
            .to_string();
        match self.audio.load_soundfont_slot(slot, path) {
            Ok(presets) => {
                let s = slot.min(2);
                let default_gm = [0, 48, 42][s]; // Piano, String Ensemble, Cello
                let chosen_idx = presets
                    .iter()
                    .position(|p| p.bank == 0 && p.program == default_gm)
                    .unwrap_or(0);
                if let Some(p) = presets.get(chosen_idx) {
                    self.audio.set_slot_program(s, p.bank, p.program);
                }
                self.sf2_names[s] = name.clone();
                self.sf2_presets[s] = presets;
                self.sf2_selected[s] = chosen_idx;
                let voice_lbl = ["Melody", "Accompaniment", "Bass"][s];
                self.status_msg = format!(
                    "Loaded SoundFont '{name}' for {voice_lbl} ({} presets).",
                    self.sf2_presets[s].len()
                );
            }
            Err(e) => {
                self.status_msg = format!("SF2 load error: {e}");
            }
        }
    }

    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    fn load_sf2_into_all(&mut self, path: &std::path::Path) {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("gm.sf2")
            .to_string();
        match self.audio.load_soundfont_all(path) {
            Ok(presets) => {
                let gm = GmInstrumentMap::for_style(self.current().style);
                let targets = [gm.melody as i32, gm.accompaniment as i32, gm.bass as i32];
                for s in 0..3 {
                    let chosen_idx = presets
                        .iter()
                        .position(|p| p.bank == 0 && p.program == targets[s])
                        .unwrap_or(0);
                    if let Some(p) = presets.get(chosen_idx) {
                        self.audio.set_slot_program(s, p.bank, p.program);
                    }
                    self.sf2_names[s] = name.clone();
                    self.sf2_presets[s] = presets.clone();
                    self.sf2_selected[s] = chosen_idx;
                }
                self.status_msg = format!(
                    "Loaded GM SoundFont '{name}' across all 3 voices ({} presets)!",
                    presets.len()
                );
            }
            Err(e) => {
                self.status_msg = format!("SF2 load error: {e}");
            }
        }
    }

    fn save_midi_bytes_with_dialog(&mut self, default_name: &str, bytes: &[u8]) {
        #[cfg(target_os = "macos")]
        {
            let script = format!(
                "POSIX path of (choose file name with prompt \"Save MIDI Composition\" default name \"{default_name}\")"
            );
            match std::process::Command::new("osascript")
                .args(["-e", &script])
                .output()
            {
                Ok(out) if out.status.success() => {
                    let chosen = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if chosen.is_empty() {
                        return;
                    }
                    let path = if chosen.to_ascii_lowercase().ends_with(".mid")
                        || chosen.to_ascii_lowercase().ends_with(".midi")
                    {
                        chosen
                    } else {
                        format!("{chosen}.mid")
                    };
                    match std::fs::write(&path, bytes) {
                        Ok(_) => self.status_msg = format!("Saved MIDI to {path}"),
                        Err(e) => self.status_msg = format!("Failed to write {path}: {e}"),
                    }
                }
                Ok(_) => {
                    self.status_msg = "Save As MIDI cancelled.".into();
                }
                Err(_) => match std::fs::write(default_name, bytes) {
                    Ok(_) => self.status_msg = format!("Saved MIDI to {default_name}"),
                    Err(e) => self.status_msg = format!("Failed to write {default_name}: {e}"),
                },
            }
        }

        #[cfg(target_os = "android")]
        {
            let downloads_path = format!("/sdcard/Download/{default_name}");
            match std::fs::write(&downloads_path, bytes) {
                Ok(_) => self.status_msg = format!("Saved MIDI to {downloads_path}"),
                Err(_) => match std::fs::write(default_name, bytes) {
                    Ok(_) => self.status_msg = format!("Saved MIDI to {default_name}"),
                    Err(e) => self.status_msg = format!("Failed to save MIDI: {e}"),
                },
            }
        }

        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "macos"), not(target_os = "android")))]
        {
            match std::fs::write(default_name, bytes) {
                Ok(_) => self.status_msg = format!("Saved MIDI to {default_name}"),
                Err(e) => self.status_msg = format!("Failed to write {default_name}: {e}"),
            }
        }

        #[cfg(target_arch = "wasm32")]
        {
            if trigger_browser_download(default_name, bytes).is_ok() {
                self.status_msg = format!("Downloaded {default_name}");
            } else {
                self.status_msg = "Browser MIDI download failed".into();
            }
        }
    }

    fn save_section_midi_as(&mut self) {
        let sec = self.current();
        let instruments = GmInstrumentMap::for_style(sec.style);
        let expr = MidiExpression {
            sustain_pedal: self.sustain_pedal,
            rubato: self.rubato_amount,
        };
        let bytes = match to_midi_bytes_with_expression(&sec.composition, instruments, expr) {
            Ok(b) => b,
            Err(e) => {
                self.status_msg = format!("MIDI export failed: {e}");
                return;
            }
        };
        let default_name = format!(
            "wuerfel_{}_{:?}_seed{}.mid",
            sec.name.replace(' ', "_"),
            sec.style,
            sec.config.seed
        )
        .to_ascii_lowercase()
        .replace('#', "s");
        self.save_midi_bytes_with_dialog(&default_name, &bytes);
    }

    fn save_full_work_midi_as(&mut self) {
        let pairs: Vec<(&SolvedComposition, GmInstrumentMap)> = self
            .sections
            .iter()
            .map(|s| (&s.composition, GmInstrumentMap::for_style(s.style)))
            .collect();
        let expr = MidiExpression {
            sustain_pedal: self.sustain_pedal,
            rubato: self.rubato_amount,
        };
        let bytes = match work_to_midi_bytes_with_expression(&pairs, expr) {
            Ok(b) => b,
            Err(e) => {
                self.status_msg = format!("Full work MIDI export failed: {e}");
                return;
            }
        };
        let default_name = format!("wuerfel_full_work_{}sections.mid", self.sections.len());
        self.save_midi_bytes_with_dialog(&default_name, &bytes);
    }

    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    fn run_ai_prompt(&mut self) {
        let prompt = self.ai_prompt.trim().to_string();
        if prompt.is_empty() {
            return;
        }
        if self.ai_compiler.is_none() {
            match wuerfel_aiep::WuerfelAiCompiler::load_default() {
                Ok(c) => {
                    self.ai_compiler = Some(c);
                    self.ai_load_error = None;
                }
                Err(e) => {
                    self.ai_load_error = Some(e.clone());
                    self.status_msg = format!("AI model not loaded: {e}");
                    return;
                }
            }
        }
        let compiled = match self.ai_compiler.as_ref().unwrap().compile_prompt(&prompt) {
            Ok(res) => res,
            Err(e) => {
                self.status_msg = format!("AI parse error: {e}");
                return;
            }
        };

        let mut total_ms = 0.0;
        let mut jsons = Vec::with_capacity(compiled.len());
        for (raw, cmd, ms) in compiled {
            total_ms += ms;
            jsons.push(raw);
            if let Err(e) = self.apply_aiep_command(cmd) {
                self.status_msg = format!("AI command error: {e}");
                return;
            }
        }
        self.ai_last_json = jsons.join(" ; ");
        self.status_msg = format!(
            "AI ({:.1} ms): ran {} command(s) -> {}",
            total_ms,
            jsons.len(),
            self.ai_last_json
        );
    }

    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    fn apply_aiep_command(&mut self, cmd: wuerfel_aiep::WuerfelCommand) -> Result<(), String> {
        use wuerfel_aiep::{
            apply_curve_name, parse_chord_quality, parse_counterpoint_kind, parse_mode,
            parse_pitch_class, parse_style, parse_time_sig, parse_variation_kind,
            resolve_modulation_key, template_for_style, WuerfelCommand,
        };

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
                let sec = self.current_mut();
                if let Some(st_s) = style.as_deref() {
                    let st = parse_style(st_s)?;
                    sec.style = st;
                    sec.form = FormChoice::for_style(st);
                    sec.library = FragmentLibrary::for_style(st);
                }
                if let Some(k_s) = key.as_deref() {
                    sec.tonic = parse_pitch_class(k_s)?;
                }
                if let Some(m_s) = mode.as_deref() {
                    sec.mode = parse_mode(m_s)?;
                }
                let eff_key = Key::new(sec.tonic, sec.mode);
                sec.template = template_for_style(sec.style, eff_key, bars);
                if let Some(ts_s) = time_sig.as_deref() {
                    let ts = parse_time_sig(ts_s)?;
                    sec.time_signature = ts;
                    sec.template.time_signature = ts;
                } else {
                    sec.time_signature = sec.template.time_signature;
                }
                if let Some(b) = bpm {
                    sec.template.bpm = b.clamp(40, 220);
                }
                if let Some(c_s) = curve.as_deref() {
                    apply_curve_name(&mut sec.template, c_s)?;
                    sec.golden_ratio_enabled = !c_s.eq_ignore_ascii_case("flat");
                }
                if let Some(s) = seed {
                    sec.config.seed = s;
                } else {
                    // Advance seed on every AI compose so repeated prompts always create fresh music
                    sec.config.seed = sec
                        .config
                        .seed
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407)
                        % 999_999;
                }
                if let Some(t) = temperature {
                    sec.config.temperature = t.clamp(0.0, 1.0);
                } else if sec.config.temperature < 0.25 {
                    sec.config.temperature = 0.35;
                }
                sec.selected_bar = 0;
                sec.re_solve();
                self.sync_sketcher_bar_ticks();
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
                let cur = self.current().clone();
                let st = match style.as_deref() {
                    Some(s) => parse_style(s)?,
                    None => cur.style,
                };
                let tonic = match key.as_deref() {
                    Some(k) => parse_pitch_class(k)?,
                    None => cur.tonic,
                };
                let m = match mode.as_deref() {
                    Some(ms) => parse_mode(ms)?,
                    None => cur.mode,
                };
                let eff_key = Key::new(tonic, m);
                let mut tpl = template_for_style(st, eff_key, bars);
                if let Some(ts_s) = time_sig.as_deref() {
                    tpl.time_signature = parse_time_sig(ts_s)?;
                }
                if let Some(b) = bpm {
                    tpl.bpm = b.clamp(40, 220);
                }
                let mut golden = true;
                if let Some(c_s) = curve.as_deref() {
                    apply_curve_name(&mut tpl, c_s)?;
                    golden = !c_s.eq_ignore_ascii_case("flat");
                }
                let lib = FragmentLibrary::for_style(st);
                let cfg = SolverConfig {
                    seed: seed.unwrap_or_else(|| cur.config.seed.wrapping_add(137) % 999_999),
                    ..Default::default()
                };
                let comp = solve(&tpl, &lib, &cfg).map_err(|e| e.to_string())?;
                let letter = (b'A' + (self.sections.len() % 26) as u8) as char;
                let sec_name = name.unwrap_or_else(|| format!("Section {letter}"));
                let ts = tpl.time_signature;
                self.sections.push(SectionState {
                    name: sec_name,
                    style: st,
                    form: FormChoice::for_style(st),
                    tonic,
                    mode: m,
                    time_signature: ts,
                    golden_ratio_enabled: golden,
                    library: lib,
                    template: tpl,
                    config: cfg,
                    composition: comp,
                    selected_bar: 0,
                });
                self.active_section = self.sections.len() - 1;
                self.sync_sketcher_bar_ticks();
            }

            WuerfelCommand::DuplicateSection => {
                self.duplicate_active_section();
                self.current_mut().roll_dice();
            }

            WuerfelCommand::SelectSection { index } => {
                let idx = index.saturating_sub(1);
                if idx >= self.sections.len() {
                    return Err(format!(
                        "Section {index} out of range (1..={})",
                        self.sections.len()
                    ));
                }
                self.active_section = idx;
                self.sync_sketcher_bar_ticks();
            }

            WuerfelCommand::SetStyle { style } => {
                let st = parse_style(&style)?;
                let sec = self.current_mut();
                sec.style = st;
                sec.form = FormChoice::for_style(st);
                sec.library = FragmentLibrary::for_style(st);
                if st == StylePack::Tchaikovsky {
                    sec.time_signature = TimeSignature::THREE_FOUR;
                }
                sec.config.seed = sec
                    .config
                    .seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407)
                    % 999_999;
                if sec.config.temperature < 0.25 {
                    sec.config.temperature = 0.35;
                }
                sec.rebuild_template();
                self.sync_sketcher_bar_ticks();
            }

            WuerfelCommand::SetKey { key, mode } => {
                let tonic = parse_pitch_class(&key)?;
                let sec = self.current_mut();
                sec.tonic = tonic;
                if let Some(m_s) = mode.as_deref() {
                    sec.mode = parse_mode(m_s)?;
                }
                sec.template.key = Key::new(sec.tonic, sec.mode);
                sec.re_solve();
            }

            WuerfelCommand::SetTempo { bpm } => {
                let clamped = bpm.clamp(40, 220);
                let sec = self.current_mut();
                sec.template.bpm = clamped;
                sec.composition.template.bpm = clamped;
            }

            WuerfelCommand::SetTimeSig { time_sig } => {
                let ts = parse_time_sig(&time_sig)?;
                let sec = self.current_mut();
                sec.time_signature = ts;
                sec.template.time_signature = ts;
                sec.re_solve();
                self.sync_sketcher_bar_ticks();
            }

            WuerfelCommand::SetCurve { curve } => {
                let sec = self.current_mut();
                apply_curve_name(&mut sec.template, &curve)?;
                sec.golden_ratio_enabled = !curve.eq_ignore_ascii_case("flat");
                sec.re_solve();
            }

            WuerfelCommand::SetTemperature { temperature } => {
                let sec = self.current_mut();
                sec.config.temperature = temperature.clamp(0.0, 1.0);
                sec.re_solve();
            }

            WuerfelCommand::Modulate {
                bar,
                target,
                key,
                mode,
            } => {
                let sec = self.current_mut();
                let target_key = resolve_modulation_key(
                    sec.template.key,
                    target.as_deref(),
                    key.as_deref(),
                    mode.as_deref(),
                )?;
                let bar_idx = bar
                    .saturating_sub(1)
                    .clamp(1, sec.template.bars.len().saturating_sub(1));
                sec.template.apply_pivot_modulation(bar_idx, target_key);
                sec.re_solve();
            }

            WuerfelCommand::AddVariation { kind } => {
                let vk = parse_variation_kind(&kind)?;
                self.add_variation_from_active(vk);
            }

            WuerfelCommand::AddCounterpoint { kind } => {
                let ck = parse_counterpoint_kind(&kind)?;
                self.add_counterpoint_from_active(ck);
            }

            WuerfelCommand::SetChord {
                bar,
                degree,
                quality,
            } => {
                let sec = self.current_mut();
                let bar_idx = bar.saturating_sub(1);
                if bar_idx >= sec.template.bars.len() {
                    return Err(format!(
                        "Bar {bar} out of range (1..={})",
                        sec.template.bars.len()
                    ));
                }
                let deg0 = degree.saturating_sub(1) % 7;
                let eff_key = sec.template.effective_key(bar_idx);
                let chord = match quality.as_deref() {
                    Some(q) => Chord::new(deg0, parse_chord_quality(q)?),
                    None => eff_key.diatonic_triad(deg0),
                };
                let func = match deg0 {
                    0 | 2 | 5 => HarmonicFunction::Tonic,
                    1 | 3 => HarmonicFunction::Predominant,
                    _ => HarmonicFunction::Dominant,
                };
                sec.template.bars[bar_idx].chord = chord;
                sec.template.bars[bar_idx].function = func;
                sec.re_solve();
            }

            WuerfelCommand::Reroll { temperature, seed } => {
                let sec = self.current_mut();
                if let Some(t) = temperature {
                    sec.config.temperature = t.clamp(0.0, 1.0);
                }
                if let Some(s) = seed {
                    sec.config.seed = s;
                    sec.re_solve();
                } else {
                    sec.roll_dice();
                }
            }

            WuerfelCommand::GeneratePianoMelody {
                temperature,
                ornament_density,
                dynamic_phrasing,
            } => {
                if let Some(od) = ornament_density {
                    self.ornament_density = od.clamp(0.0, 1.0);
                }
                if let Some(dp) = dynamic_phrasing {
                    self.dynamic_phrasing = dp;
                }
                self.generate_neural_piano_melody(temperature.unwrap_or(0.60))?;
            }
        }
        Ok(())
    }

    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    fn generate_neural_piano_melody(&mut self, temperature: f32) -> Result<(), String> {
        if self.piano_ai.is_none() {
            match wuerfel_aiep::WuerfelPianoGenerator::load_default() {
                Ok(g) => self.piano_ai = Some(g),
                Err(e) => {
                    self.status_msg = format!("Piano AI model not ready: {e}");
                    return Err(e);
                }
            }
        }
        let t0 = std::time::Instant::now();
        let tpl = self.current().template.clone();
        let comp = self.current().composition.clone();
        let opts = wuerfel_aiep::PianoGenOptions {
            temperature,
            ornament_density: self.ornament_density,
            dynamic_phrasing: self.dynamic_phrasing,
        };
        let bars = self
            .piano_ai
            .as_ref()
            .unwrap()
            .generate_melody_bars(&tpl, Some(&comp), opts);
        let total_notes: usize = bars.iter().map(|b| b.len()).sum();
        let ms = t0.elapsed().as_secs_f64() * 1000.0;

        let apply_dyn = self.dynamic_phrasing;
        let orn_pct = (self.ornament_density * 100.0).round() as u32;
        let sec = self.current_mut();
        if let Some(mel_track) = sec.composition.tracks.get_mut(&VoiceRole::Melody) {
            for (bar_slot, new_notes) in mel_track.iter_mut().zip(bars.into_iter()) {
                bar_slot.fragment_id = "ai_piano_10m".into();
                bar_slot.notes = new_notes;
            }
        }
        if apply_dyn {
            wuerfel_aiep::apply_dynamic_phrasing(&mut sec.composition);
        }
        self.status_msg = format!(
            "Piano AI (10M Q8, {:.0} ms, ornaments {}%{}): generated {} notes across {} bars!",
            ms,
            orn_pct,
            if apply_dyn { ", cresc/dim" } else { "" },
            total_notes,
            tpl.bars.len()
        );
        Ok(())
    }
}

#[cfg(target_arch = "wasm32")]
fn trigger_browser_download(filename: &str, bytes: &[u8]) -> Result<(), wasm_bindgen::JsValue> {
    use wasm_bindgen::JsCast;
    let window = web_sys::window().ok_or("no window")?;

    // If running inside our Android WebView APK, save directly via the native Android bridge
    if let Ok(bridge) = js_sys::Reflect::get(&window, &wasm_bindgen::JsValue::from_str("WuerfelAndroid")) {
        if !bridge.is_undefined() && !bridge.is_null() {
            if let Ok(func) = js_sys::Reflect::get(&bridge, &wasm_bindgen::JsValue::from_str("saveMidiBase64")) {
                if let Some(f) = func.dyn_ref::<js_sys::Function>() {
                    let b64 = encode_base64(bytes);
                    let _ = f.call2(
                        &bridge,
                        &wasm_bindgen::JsValue::from_str(filename),
                        &wasm_bindgen::JsValue::from_str(&b64),
                    );
                    return Ok(());
                }
            }
        }
    }

    let array = js_sys::Uint8Array::from(bytes);
    let parts = js_sys::Array::new();
    parts.push(&array.buffer());
    let opts = web_sys::BlobPropertyBag::new();
    opts.set_type("audio/midi");
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &opts)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob)?;

    let document = window.document().ok_or("no document")?;
    let a = document
        .create_element("a")?
        .dyn_into::<web_sys::HtmlAnchorElement>()?;
    a.set_href(&url);
    a.set_download(filename);
    a.click();
    let _ = web_sys::Url::revoke_object_url(&url);
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn encode_base64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

impl eframe::App for WuerfelApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.audio.is_playing() {
            ctx.request_repaint();
        } else {
            self.playing_full_work = false;
        }

        // Keyboard shortcuts: R = Roll Dice, Space = Play/Stop active section
        if !ctx.wants_keyboard_input() {
            if ctx.input(|i| i.key_pressed(egui::Key::R)) {
                self.status_msg = self.current_mut().roll_dice();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
                if self.audio.is_playing() {
                    self.audio.stop();
                } else {
                    self.play_active_section();
                }
            }
        }

        // Top Control Bar + Multi-Section Work Strip
        egui::TopBottomPanel::top("top_controls").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if let Some(ref tex) = self.mozart_icon {
                    ui.add(
                        egui::Image::new(tex)
                            .fit_to_exact_size(egui::vec2(28.0, 28.0))
                            .rounding(6.0),
                    )
                    .on_hover_text("Wolfgang Amadeus Mozart — Musikalisches Würfelspiel (1787)");
                }
                ui.heading(
                    RichText::new("WUERFEL")
                        .strong()
                        .color(Color32::from_rgb(245, 198, 70)),
                );
                ui.separator();

                let sec = &mut self.sections[self.active_section];

                // Style Selector
                let prev_style = sec.style;
                egui::ComboBox::from_id_salt("style_cb")
                    .selected_text(format!("{:?}", sec.style))
                    .width(88.0)
                    .show_ui(ui, |ui| {
                        for s in [
                            StylePack::Maestro,
                            StylePack::Fusion,
                            StylePack::Bach,
                            StylePack::Beethoven,
                            StylePack::Chopin,
                            StylePack::Mendelssohn,
                            StylePack::Debussy,
                            StylePack::Tchaikovsky,
                            StylePack::Puccini,
                            StylePack::Classical,
                            StylePack::Romantic,
                            StylePack::Baroque,
                            StylePack::Jazz,
                            StylePack::Ambient,
                        ] {
                            let lbl = if s == StylePack::Maestro {
                                "Concert Piano (Maestro)".to_string()
                            } else if s == StylePack::Fusion {
                                "All-Styles Mix (Fusion)".to_string()
                            } else {
                                format!("{s:?}")
                            };
                            ui.selectable_value(&mut sec.style, s, lbl);
                        }
                    });
                if sec.style != prev_style {
                    sec.library = FragmentLibrary::for_style(sec.style);
                    sec.form = match sec.style {
                        StylePack::Maestro => FormChoice::Maestro16,
                        StylePack::Fusion => FormChoice::Fusion16,
                        StylePack::Bach => FormChoice::Bach12,
                        StylePack::Beethoven => FormChoice::Beethoven16,
                        StylePack::Chopin => FormChoice::Chopin16,
                        StylePack::Mendelssohn => FormChoice::Mendelssohn16,
                        StylePack::Debussy => FormChoice::Debussy16,
                        StylePack::Tchaikovsky => FormChoice::Tchaikovsky16,
                        StylePack::Puccini => FormChoice::Puccini16,
                        StylePack::Classical => FormChoice::Classical8,
                        StylePack::Romantic => FormChoice::Romantic16,
                        StylePack::Baroque => FormChoice::Baroque12,
                        StylePack::Jazz => FormChoice::Jazz12,
                        StylePack::Ambient => FormChoice::Ambient16,
                    };
                    if sec.style == StylePack::Tchaikovsky {
                        sec.time_signature = TimeSignature::THREE_FOUR;
                    }
                    let new_ticks = sec.time_signature.bar_ticks();
                    self.status_msg = sec.rebuild_template();
                    self.sketcher.set_bar_ticks(new_ticks);
                }

                // Form Selector
                let prev_form = sec.form;
                egui::ComboBox::from_id_salt("form_cb")
                    .selected_text(sec.form.label())
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        for f in [
                            FormChoice::Fusion16,
                            FormChoice::Bach12,
                            FormChoice::Beethoven16,
                            FormChoice::Chopin16,
                            FormChoice::Mendelssohn16,
                            FormChoice::Debussy16,
                            FormChoice::Tchaikovsky16,
                            FormChoice::Puccini16,
                            FormChoice::Classical8,
                            FormChoice::Fibonacci16,
                            FormChoice::Romantic16,
                            FormChoice::Baroque12,
                            FormChoice::Jazz12,
                            FormChoice::Ambient16,
                        ] {
                            ui.selectable_value(&mut sec.form, f, f.label());
                        }
                    });
                if sec.form != prev_form {
                    self.status_msg = sec.rebuild_template();
                }

                // Key & Mode
                let prev_tonic = sec.tonic;
                egui::ComboBox::from_id_salt("tonic_cb")
                    .selected_text(format!("{}", sec.tonic))
                    .width(44.0)
                    .show_ui(ui, |ui| {
                        for p in [
                            PitchClass::C, PitchClass::Cs, PitchClass::D, PitchClass::Ds,
                            PitchClass::E, PitchClass::F, PitchClass::Fs, PitchClass::G,
                            PitchClass::Gs, PitchClass::A, PitchClass::As, PitchClass::B,
                        ] {
                            ui.selectable_value(&mut sec.tonic, p, format!("{p}"));
                        }
                    });
                let prev_mode = sec.mode;
                egui::ComboBox::from_id_salt("mode_cb")
                    .selected_text(format!("{:?}", sec.mode))
                    .width(98.0)
                    .show_ui(ui, |ui| {
                        for m in [
                            Mode::Major,
                            Mode::NaturalMinor,
                            Mode::HarmonicMinor,
                            Mode::Dorian,
                            Mode::Lydian,
                            Mode::Mixolydian,
                        ] {
                            ui.selectable_value(&mut sec.mode, m, format!("{m:?}"));
                        }
                    });
                if sec.tonic != prev_tonic || sec.mode != prev_mode {
                    self.status_msg = sec.rebuild_template();
                }

                // Time Signature Selector
                let prev_ts = sec.time_signature;
                egui::ComboBox::from_id_salt("timesig_cb")
                    .selected_text(format!("{}", sec.time_signature))
                    .width(50.0)
                    .show_ui(ui, |ui| {
                        for &ts in TimeSignature::PRESETS {
                            ui.selectable_value(&mut sec.time_signature, ts, format!("{ts}"));
                        }
                    });
                if sec.time_signature != prev_ts {
                    sec.template.time_signature = sec.time_signature;
                    let new_ticks = sec.time_signature.bar_ticks();
                    let msg = format!(
                        "{}: changed time signature to {}",
                        sec.name, sec.time_signature
                    );
                    let _ = sec.re_solve();
                    self.sketcher.set_bar_ticks(new_ticks);
                    self.status_msg = msg;
                }

                ui.separator();

                // Golden Ratio Toggle
                if ui
                    .checkbox(&mut self.sections[self.active_section].golden_ratio_enabled, "Golden Ratio")
                    .changed()
                {
                    let sec = &mut self.sections[self.active_section];
                    sec.apply_curve_toggle();
                    self.status_msg = sec.re_solve();
                }

                // Roll Dice Button
                let dice_btn = egui::Button::new(
                    RichText::new("Roll Dice (R)")
                        .strong()
                        .color(Color32::BLACK),
                )
                .fill(Color32::from_rgb(245, 198, 70));
                if ui.add(dice_btn).clicked() {
                    self.status_msg = self.current_mut().roll_dice();
                }

                // Play / Stop Active Section
                let playing = self.audio.is_playing();
                let play_btn = egui::Button::new(
                    RichText::new(if playing { "Stop (Space)" } else { "Play Section" })
                        .strong()
                        .color(Color32::WHITE),
                )
                .fill(if playing {
                    Color32::from_rgb(195, 65, 65)
                } else {
                    Color32::from_rgb(46, 138, 92)
                });
                if ui.add(play_btn).clicked() {
                    if playing {
                        self.audio.stop();
                    } else {
                        self.play_active_section();
                    }
                }

                if ui.button("Save Section .mid...").clicked() {
                    self.save_section_midi_as();
                }

                ui.toggle_value(&mut self.show_weights, "Solver Weights");
            });

            // Multi-Section Work Strip
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(3.0);
            ui.horizontal_wrapped(|ui| {
                let total_bars: usize = self.sections.iter().map(|s| s.template.bars.len()).sum();
                ui.label(
                    RichText::new(format!("Work ({} bars):", total_bars))
                        .strong()
                        .size(12.0)
                        .color(Color32::from_rgb(185, 195, 215)),
                );

                let mut switch_to = None;
                for (idx, sec) in self.sections.iter().enumerate() {
                    let is_active = idx == self.active_section;
                    let pill_txt = format!(
                        "{}: {} ({}b {})",
                        idx + 1,
                        sec.name,
                        sec.template.bars.len(),
                        sec.tonic
                    );
                    let btn = egui::Button::new(
                        RichText::new(pill_txt)
                            .size(11.5)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(if is_active {
                        Color32::from_rgb(56, 98, 150)
                    } else {
                        Color32::from_rgb(36, 41, 54)
                    });
                    if ui.add(btn).clicked() {
                        switch_to = Some(idx);
                    }
                }
                if let Some(idx) = switch_to {
                    self.active_section = idx;
                    self.sync_sketcher_bar_ticks();
                }

                let add_btn = egui::Button::new(
                    RichText::new("+ Add Section")
                        .strong()
                        .size(11.5)
                        .color(Color32::WHITE),
                )
                .fill(Color32::from_rgb(76, 52, 118));
                if ui
                    .add(add_btn)
                    .on_hover_text("Append a new section (B, C, D...) to build a complete multi-section work")
                    .clicked()
                {
                    self.add_new_section();
                }

                if ui
                    .button("+ Dup (A')")
                    .on_hover_text("Duplicate this section (including all locks & Hookpad edits) as a variation")
                    .clicked()
                {
                    self.duplicate_active_section();
                }

                // + Variation menu (Theme & Variations engine from the active section)
                let mut chosen_var: Option<VariationKind> = None;
                ui.menu_button(
                    RichText::new("+ Variation v")
                        .strong()
                        .size(11.5)
                        .color(Color32::from_rgb(245, 205, 95)),
                    |ui| {
                        ui.label(
                            RichText::new("Generate a variation of the current section:")
                                .size(11.0)
                                .color(Color32::from_rgb(165, 175, 195)),
                        );
                        ui.separator();
                        for &kind in VariationKind::ALL {
                            if ui.button(kind.label()).clicked() {
                                chosen_var = Some(kind);
                                ui.close_menu();
                            }
                        }
                    },
                );
                if let Some(kind) = chosen_var {
                    self.add_variation_from_active(kind);
                }

                // + Canon / Fugue menu (3-voice polyphonic imitation from the active section's Subject)
                let mut chosen_cp: Option<CounterpointKind> = None;
                ui.menu_button(
                    RichText::new("+ Canon/Fugue v")
                        .strong()
                        .size(11.5)
                        .color(Color32::from_rgb(130, 215, 240)),
                    |ui| {
                        ui.label(
                            RichText::new("Build 3-voice imitation from this section's melody:")
                                .size(11.0)
                                .color(Color32::from_rgb(165, 175, 195)),
                        );
                        ui.separator();
                        for &kind in CounterpointKind::ALL {
                            if ui.button(kind.label()).clicked() {
                                chosen_cp = Some(kind);
                                ui.close_menu();
                            }
                        }
                    },
                );
                if let Some(kind) = chosen_cp {
                    self.add_counterpoint_from_active(kind);
                }

                ui.separator();
                ui.label(RichText::new("Name:").size(11.0));
                ui.add(
                    egui::TextEdit::singleline(&mut self.sections[self.active_section].name)
                        .desired_width(82.0),
                );

                if self.sections.len() > 1 {
                    if self.active_section > 0 && ui.button("<").on_hover_text("Move section left").clicked() {
                        self.sections.swap(self.active_section, self.active_section - 1);
                        self.active_section -= 1;
                    }
                    if self.active_section + 1 < self.sections.len()
                        && ui.button(">").on_hover_text("Move section right").clicked()
                    {
                        self.sections.swap(self.active_section, self.active_section + 1);
                        self.active_section += 1;
                    }
                    let del_btn = egui::Button::new(
                        RichText::new("Del").size(11.0).color(Color32::WHITE),
                    )
                    .fill(Color32::from_rgb(125, 48, 48));
                    if ui.add(del_btn).on_hover_text("Delete active section").clicked() {
                        self.sections.remove(self.active_section);
                        self.active_section = self.active_section.min(self.sections.len() - 1);
                        self.sync_sketcher_bar_ticks();
                        self.status_msg = format!("Removed section ({} remaining).", self.sections.len());
                    }

                    ui.separator();
                    let play_work_btn = egui::Button::new(
                        RichText::new("Play Full Work")
                            .strong()
                            .size(11.5)
                            .color(Color32::WHITE),
                    )
                    .fill(Color32::from_rgb(38, 122, 118));
                    if ui.add(play_work_btn).clicked() {
                        self.play_full_work();
                    }

                    let save_work_btn = egui::Button::new(
                        RichText::new("Save Full Work .mid...")
                            .strong()
                            .size(11.5)
                            .color(Color32::BLACK),
                    )
                    .fill(Color32::from_rgb(120, 205, 230));
                    if ui.add(save_work_btn).clicked() {
                        self.save_full_work_midi_as();
                    }
                }
            });

            // Inbuilt Micro-AI Natural-Language Prompt Bar (Desktop)
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
            {
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(3.0);
                ui.horizontal_wrapped(|ui| {
                    let (badge_text, badge_color) = if let Some(ref c) = self.ai_compiler {
                        let q = if c.is_quantized { "Q8" } else { "F32" };
                        (
                            format!("1. Command AI ({:.1}M {q})", c.param_count as f64 / 1_000_000.0),
                            Color32::from_rgb(46, 138, 92),
                        )
                    } else {
                        ("1. Command AI (Offline)".to_string(), Color32::from_rgb(120, 74, 52))
                    };
                    ui.label(
                        RichText::new(badge_text)
                            .strong()
                            .size(11.5)
                            .color(Color32::WHITE)
                            .background_color(badge_color),
                    );

                    // Cap input width so right-side buttons NEVER overflow even on 4K or narrow windows
                    let input_w = (ui.available_width() - 330.0).clamp(200.0, 620.0);
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.ai_prompt)
                            .desired_width(input_w)
                            .hint_text("Describe a mood or style (chain with ';') e.g. dreamy impressionist waltz; modulate to dominant at bar 9"),
                    );
                    let submitted =
                        resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

                    let run_btn = egui::Button::new(
                        RichText::new("Run AI")
                            .strong()
                            .size(11.5)
                            .color(Color32::WHITE),
                    )
                    .fill(Color32::from_rgb(66, 108, 178));
                    if ui.add(run_btn).clicked() || submitted {
                        self.run_ai_prompt();
                    }

                    let piano_ai_btn = egui::Button::new(
                        RichText::new("2. AI Piano Melody")
                            .strong()
                            .size(11.5)
                            .color(Color32::WHITE),
                    )
                    .fill(Color32::from_rgb(122, 68, 168));
                    if ui
                        .add(piano_ai_btn)
                        .on_hover_text("Step 2: Generate a singing legato concert-piano melody bar-by-bar using the 10M Piano-e-Competition neural model")
                        .clicked()
                    {
                        let _ = self.generate_neural_piano_melody(0.55);
                    }

                    let sf2_active = self.audio.has_any_soundfont();
                    let sf2_btn = egui::Button::new(
                        RichText::new(if sf2_active { "SF2 Voices ✓" } else { "Load SF2..." })
                            .strong()
                            .size(11.5)
                            .color(Color32::WHITE),
                    )
                    .fill(if sf2_active {
                        Color32::from_rgb(38, 128, 86)
                    } else {
                        Color32::from_rgb(156, 94, 42)
                    });
                    if ui
                        .add(sf2_btn)
                        .on_hover_text("Load 1 GM .sf2 or 3 independent SoundFont (.sf2) instruments for Melody, Accompaniment & Bass")
                        .clicked()
                    {
                        self.show_sf2 = !self.show_sf2;
                    }

                    let help_btn = egui::Button::new(
                        RichText::new("Help / How-To")
                            .strong()
                            .size(11.5)
                            .color(Color32::BLACK),
                    )
                    .fill(Color32::from_rgb(235, 198, 92));
                    if ui
                        .add(help_btn)
                        .on_hover_text("Open the AI workflow & prompting guide")
                        .clicked()
                    {
                        self.show_help = !self.show_help;
                    }
                });

                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("Quick Prompts:")
                            .size(10.5)
                            .color(Color32::from_rgb(165, 175, 195)),
                    );
                    let presets: &[(&str, &str)] = &[
                        ("Dreamy Waltz", "something dreamy and floating"),
                        ("Stormy Symphony", "something dramatic and stormy"),
                        ("Sad Nocturne", "something sad and tender"),
                        ("Maestro Piano", "switch to Maestro concert piano"),
                        ("Chopin + Mod V", "write a 16-bar Chopin nocturne in E minor 6/8 at 72 bpm; modulate to dominant at bar 9"),
                        ("+ Ornament Var", "add an ornamented variation"),
                        ("+ 3-Voice Fugue", "add a 3-voice fugue"),
                        ("Surprise Me", "surprise me"),
                    ];
                    for &(label, prompt_str) in presets {
                        if ui
                            .add(
                                egui::Button::new(RichText::new(label).size(10.5).color(Color32::WHITE))
                                    .fill(Color32::from_rgb(44, 50, 66)),
                            )
                            .on_hover_text(prompt_str)
                            .clicked()
                        {
                            self.ai_prompt = prompt_str.to_string();
                            self.run_ai_prompt();
                        }
                    }
                });

                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("Expression:")
                            .strong()
                            .size(10.5)
                            .color(Color32::from_rgb(185, 195, 215)),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.ornament_density, 0.0..=1.0)
                            .fixed_decimals(2)
                            .text("Ornaments"),
                    )
                    .on_hover_text("0.00 = Pure singing legato | 0.45 = Balanced classical | 1.00 = Virtuoso fireworks");

                    if ui
                        .checkbox(&mut self.dynamic_phrasing, "Dynamics (Cresc/Dim)")
                        .on_hover_text("Shape note velocities along the Golden Ratio arc and 4-bar phrase swells")
                        .changed()
                        && self.dynamic_phrasing
                    {
                        wuerfel_aiep::apply_dynamic_phrasing(&mut self.current_mut().composition);
                        self.status_msg = "Applied Golden Ratio crescendo/diminuendo phrasing to active section.".into();
                    }

                    ui.checkbox(&mut self.sustain_pedal, "Pedal (CC64)")
                        .on_hover_text("Embed pianist harmonic Sustain Pedal (CC64) on bar boundaries in exported MIDI");

                    ui.add(
                        egui::Slider::new(&mut self.rubato_amount, 0.0..=1.0)
                            .fixed_decimals(2)
                            .text("Rubato"),
                    )
                    .on_hover_text("Expressive tempo breathing (climax surge & cadential ritardando) in exported MIDI");
                });

                // 3-Voice Independent SF2 SoundFont Mixer Panel
                if self.show_sf2 {
                    ui.add_space(4.0);
                    egui::Frame::none()
                        .fill(Color32::from_rgb(24, 28, 38))
                        .rounding(6.0)
                        .inner_margin(egui::Margin::symmetric(8.0, 6.0))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new("3-Voice SoundFont (.sf2) Studio:")
                                        .strong()
                                        .size(11.5)
                                        .color(Color32::from_rgb(245, 198, 70)),
                                );
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Load 1 GM .sf2 (All 3)...")
                                                .strong()
                                                .size(11.0)
                                                .color(Color32::WHITE),
                                        )
                                        .fill(Color32::from_rgb(46, 122, 92)),
                                    )
                                    .on_hover_text("Load one General MIDI .sf2 (e.g. FluidR3_GM.sf2) across Melody, Accomp & Bass")
                                    .clicked()
                                {
                                    if let Some(path) = Self::pick_sf2_file_dialog() {
                                        self.load_sf2_into_all(&path);
                                    }
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Clear SF2")
                                                .size(11.0)
                                                .color(Color32::WHITE),
                                        )
                                        .fill(Color32::from_rgb(110, 50, 50)),
                                    )
                                    .clicked()
                                {
                                    self.audio.clear_soundfonts();
                                    self.sf2_names =
                                        ["Built-in".into(), "Built-in".into(), "Built-in".into()];
                                    self.sf2_presets = [Vec::new(), Vec::new(), Vec::new()];
                                    self.sf2_selected = [0, 0, 0];
                                    self.status_msg = "Reverted to built-in zero-config synth.".into();
                                }
                                ui.label(
                                    RichText::new("Tip: drop any .sf2 into ./soundfonts/ to auto-load on startup!")
                                        .size(10.5)
                                        .color(Color32::from_rgb(155, 165, 185)),
                                );
                            });

                            ui.add_space(4.0);
                            let voice_labels = ["Melody:", "Accomp:", "Bass:  "];
                            for slot in 0..3 {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(voice_labels[slot])
                                            .monospace()
                                            .strong()
                                            .size(11.5)
                                            .color(Color32::from_rgb(190, 210, 235)),
                                    );
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Import .sf2...")
                                                    .size(11.0)
                                                    .color(Color32::WHITE),
                                            )
                                            .fill(Color32::from_rgb(62, 86, 134)),
                                        )
                                        .clicked()
                                    {
                                        if let Some(path) = Self::pick_sf2_file_dialog() {
                                            self.load_sf2_into_slot(slot, &path);
                                        }
                                    }
                                    ui.label(
                                        RichText::new(&self.sf2_names[slot])
                                            .size(11.0)
                                            .color(Color32::from_rgb(150, 215, 175)),
                                    );

                                    if !self.sf2_presets[slot].is_empty() {
                                        let cur_idx = self.sf2_selected[slot]
                                            .min(self.sf2_presets[slot].len() - 1);
                                        let cur_label = format!(
                                            "{:03}: {}",
                                            self.sf2_presets[slot][cur_idx].program,
                                            self.sf2_presets[slot][cur_idx].name
                                        );
                                        let mut new_idx = cur_idx;
                                        egui::ComboBox::from_id_salt(format!("sf2_preset_{slot}"))
                                            .selected_text(cur_label)
                                            .width(210.0)
                                            .show_ui(ui, |ui| {
                                                for (i, p) in
                                                    self.sf2_presets[slot].iter().enumerate()
                                                {
                                                    let lbl = format!("{:03}: {}", p.program, p.name);
                                                    ui.selectable_value(&mut new_idx, i, lbl);
                                                }
                                            });
                                        if new_idx != cur_idx {
                                            self.sf2_selected[slot] = new_idx;
                                            let p = &self.sf2_presets[slot][new_idx];
                                            self.audio.set_slot_program(slot, p.bank, p.program);
                                        }
                                    }

                                    if ui
                                        .add(
                                            egui::Slider::new(&mut self.sf2_volumes[slot], 0.0..=1.4)
                                                .fixed_decimals(2)
                                                .text("Vol"),
                                        )
                                        .changed()
                                    {
                                        self.audio.set_slot_volume(slot, self.sf2_volumes[slot]);
                                    }
                                });
                            }
                        });
                }
                if !self.ai_last_json.is_empty() {
                    ui.label(
                        RichText::new(format!("AIEP: {}", self.ai_last_json))
                            .monospace()
                            .size(10.5)
                            .color(Color32::from_rgb(145, 200, 175)),
                    );
                } else if let Some(ref err) = self.ai_load_error {
                    ui.label(
                        RichText::new(format!("AI model note: {err}"))
                            .size(10.5)
                            .color(Color32::from_rgb(220, 175, 110)),
                    );
                }
            }

            if self.show_weights {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let sec = &mut self.sections[self.active_section];
                    let mut changed = false;
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut sec.config.temperature, 0.0..=0.6)
                                .text("Dice Temp"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut sec.config.w_tension, 0.0..=6.0)
                                .text("Tension"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut sec.config.w_seam, 0.0..=4.0)
                                .text("Voice-Leading"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut sec.config.w_counterpoint, 0.0..=4.0)
                                .text("Counterpoint"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut sec.config.w_variety, 0.0..=3.0)
                                .text("Variety"),
                        )
                        .changed();
                    changed |= ui
                        .checkbox(&mut sec.config.enable_glue, "Passing-Tone Glue")
                        .changed();
                    if changed {
                        self.status_msg = sec.re_solve();
                    }
                });
            }
            ui.add_space(4.0);
        });

        // Bottom Status Bar
        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            let sec = self.current();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&self.status_msg)
                        .size(11.5)
                        .color(Color32::from_rgb(175, 185, 205)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "Sections: {} | Time: {} | BPM: {} | Pool: {} fragments",
                            self.sections.len(),
                            sec.template.time_signature,
                            sec.template.bpm,
                            sec.library.fragments.len()
                        ))
                        .size(11.5)
                        .color(Color32::from_rgb(145, 155, 175)),
                    );
                });
            });
        });

        // Main Central Panel: Tension Sparkline + Combinatorial Matrix + Hookpad Editor
        egui::CentralPanel::default().show(ctx, |ui| {
            let play_progress = if self.playing_full_work {
                None
            } else {
                self.audio.progress()
            };

            let sec = &mut self.sections[self.active_section];

            draw_tension_sparkline(ui, &sec.template, &sec.composition, play_progress);
            ui.add_space(8.0);

            let matrix_actions = draw_combinatorial_matrix(
                ui,
                &sec.template,
                &sec.composition,
                &sec.library,
                sec.selected_bar,
                play_progress,
            );
            for act in matrix_actions {
                match act {
                    MatrixAction::SelectBar(bar) => sec.selected_bar = bar,
                    MatrixAction::ToggleLock(bar, role) => {
                        let slot = &mut sec.template.bars[bar];
                        if slot.locked.contains_key(&role) {
                            slot.locked.remove(&role);
                        } else if let Some(sb) =
                            sec.composition.tracks.get(&role).and_then(|v| v.get(bar))
                        {
                            slot.lock(role, sb.fragment_id.clone());
                        }
                        self.status_msg = sec.re_solve();
                    }
                    MatrixAction::SwapFragment(bar, role, frag_id) => {
                        sec.template.bars[bar].lock(role, frag_id);
                        self.status_msg = sec.re_solve();
                    }
                }
            }

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);

            let hookpad_actions = draw_hookpad_panel(
                ui,
                &mut self.editor_tab,
                &mut self.edit_voice,
                &mut self.output_snap,
                &mut self.brush_ticks,
                &mut self.output_dotted,
                &sec.template,
                &mut sec.composition,
                sec.selected_bar,
                &mut self.sketcher,
            );
            for act in hookpad_actions {
                match act {
                    HookpadAction::PreviewNote(midi) => self.audio.preview_note(midi),
                    HookpadAction::ChangeBarChord(bar, chord, func) => {
                        sec.template.bars[bar].chord = chord;
                        sec.template.bars[bar].function = func;
                        self.status_msg = sec.re_solve();
                    }
                    HookpadAction::ModulateAt(bar, target_key) => {
                        let msg = sec.template.apply_pivot_modulation(bar, target_key);
                        let _ = sec.re_solve();
                        self.status_msg = msg;
                    }
                    HookpadAction::ClearModulation(bar) => {
                        sec.template.clear_modulation_at(bar);
                        let _ = sec.re_solve();
                        self.status_msg = format!("Cleared key change at Bar {}", bar + 1);
                    }
                    HookpadAction::AddFragmentToPool {
                        fragment,
                        lock_at_bar,
                        with_variations,
                    } => {
                        let id = fragment.id.clone();
                        let mut to_add = vec![fragment.clone()];
                        if with_variations {
                            to_add.extend(wuerfel_engine::generate_motif_variations(&fragment));
                        }
                        let added_count = to_add.len();
                        for f in to_add {
                            sec.library.fragments.retain(|x| x.id != f.id);
                            sec.library.fragments.push(f);
                        }
                        if let Some(bar) = lock_at_bar {
                            sec.template.bars[bar].lock(VoiceRole::Melody, id.clone());
                        }
                        let _ = sec.re_solve();
                        self.status_msg = format!(
                            "Added '{id}' ({added_count} fragment(s)) to {} pool! Pool size: {}",
                            sec.name,
                            sec.library.fragments.len()
                        );
                    }
                    HookpadAction::OutputModified => {
                        self.status_msg = format!(
                            "Edited {} bar {} ({:?}) directly — hit Play or Save MIDI.",
                            sec.name,
                            sec.selected_bar + 1,
                            self.edit_voice
                        );
                    }
                }
            }
        });

        // Interactive Help / How-To Guide Window
        if self.show_help {
            let mut open = self.show_help;
            let mut try_prompt: Option<String> = None;
            let mut run_piano_ai = false;

            egui::Window::new("Wuerfel AI & Composition Guide")
                .open(&mut open)
                .default_width(640.0)
                .default_height(520.0)
                .resizable(true)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if let Some(ref tex) = self.mozart_icon {
                                ui.add(
                                    egui::Image::new(tex)
                                        .fit_to_exact_size(egui::vec2(52.0, 52.0))
                                        .rounding(10.0),
                                );
                            }
                            ui.vertical(|ui| {
                                ui.heading(
                                    RichText::new("Wuerfel — Inspired by Mozart's Musikalisches Würfelspiel")
                                        .color(Color32::from_rgb(245, 198, 70)),
                                );
                                ui.label(
                                    RichText::new("How the Two AIs Work Together (Which Goes First)")
                                        .strong()
                                        .color(Color32::from_rgb(185, 200, 225)),
                                );
                            });
                        });
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Step 1 — Command AI (Green Badge + Prompt Bar)")
                                .strong()
                                .color(Color32::from_rgb(110, 220, 165)),
                        );
                        ui.label(
                            "Start here! Type a mood, composer style, key, tempo, or structure. \
                             The Command AI sets up the whole piece (style, chords, key, Golden Ratio \
                             tension arc, modulations, variations, and fugues) and solves all 3 voices.",
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Step 2 — Piano Melody AI (Purple '2. AI Piano Melody' Button)")
                                .strong()
                                .color(Color32::from_rgb(195, 145, 245)),
                        );
                        ui.label(
                            "Run this AFTER Step 1 whenever you want a brand-new, singing, stepwise \
                             legato melody generated by the 10M neural model trained on 2,730 real \
                             Piano-e-Competition concert performances. It automatically follows the \
                             key, mode, and Golden Ratio tension curve you set in Step 1!",
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Step 3 — Play, Edit, Roll Dice, & Expand")
                                .strong()
                                .color(Color32::from_rgb(130, 210, 240)),
                        );
                        ui.label(
                            "Press Space to listen, tweak notes in the Hookpad Piano Roll, press R \
                             (Roll Dice) for fresh permutations, add '+ Variation' or '+ Canon/Fugue' \
                             sections, and click 'Save .mid...' to export to any DAW.",
                        );

                        ui.add_space(10.0);
                        ui.separator();
                        ui.add_space(6.0);
                        ui.heading(
                            RichText::new("Example Prompts (Click 'Try' to Run Immediately)")
                                .color(Color32::from_rgb(245, 198, 70)),
                        );
                        ui.add_space(4.0);

                        let examples: &[(&str, &str)] = &[
                            ("Creative Mood — Dreamy", "something dreamy and floating"),
                            ("Creative Mood — Stormy", "something dramatic and stormy"),
                            ("Creative Mood — Sad Nocturne", "something sad and tender"),
                            ("Creative Mood — Ballet Waltz", "magical winter ballet waltz"),
                            ("Creative Mood — Surprise Me", "surprise me"),
                            ("Switch Style Anytime", "now try Puccini"),
                            ("Switch to Real Piano DNA", "switch to Maestro concert piano"),
                            ("Full Custom Composition", "compose a 16-bar Debussy impression in F# lydian 3/4 at 84 bpm"),
                            ("Chain Commands with ';'", "write a 16-bar Chopin nocturne in E minor 6/8 at 72 bpm; modulate to dominant at bar 9; add an ornamented variation"),
                            ("Change Tempo / Key", "set tempo to 120 bpm; change key to D harmonic minor"),
                            ("3-Voice Fugue from Melody", "add a 3-voice fugue"),
                        ];

                        for &(title, prompt) in examples {
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::Button::new(RichText::new("Try").size(11.0).color(Color32::WHITE))
                                            .fill(Color32::from_rgb(66, 108, 178)),
                                    )
                                    .clicked()
                                {
                                    try_prompt = Some(prompt.to_string());
                                }
                                ui.label(RichText::new(format!("{title}:")).strong().size(11.5));
                                ui.label(
                                    RichText::new(prompt)
                                        .monospace()
                                        .size(11.0)
                                        .color(Color32::from_rgb(175, 215, 235)),
                                );
                            });
                        }

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Try Step 2: AI Piano Melody")
                                            .strong()
                                            .size(11.5)
                                            .color(Color32::WHITE),
                                    )
                                    .fill(Color32::from_rgb(122, 68, 168)),
                                )
                                .clicked()
                            {
                                run_piano_ai = true;
                            }
                            ui.label("Generates a fresh singing legato melody over the active section.");
                        });

                        ui.add_space(10.0);
                        ui.separator();
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Keyboard Shortcuts:  Space = Play/Stop   |   R = Roll Dice   |   Enter = Run AI Prompt")
                                .size(11.0)
                                .color(Color32::from_rgb(180, 190, 210)),
                        );
                    });
                });

            self.show_help = open;
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
            if let Some(p) = try_prompt {
                self.ai_prompt = p;
                self.run_ai_prompt();
            }
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
            if run_piano_ai {
                let _ = self.generate_neural_piano_melody(0.55);
            }
        }
    }
}
