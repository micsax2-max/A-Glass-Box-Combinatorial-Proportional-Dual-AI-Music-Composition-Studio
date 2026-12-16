use crate::matrix::chord_roman_badge;
use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use wuerfel_engine::{
    midi_to_name, Chord, ChordQuality, Fragment, HarmonicFunction, Key, MidiNoteEvent,
    PieceTemplate, PitchAnchor, RelativeNote, SolvedComposition, Tick, VoiceRole, PPQN,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorTab {
    EditOutput,
    SketchIdea,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridSnap {
    Eighth,
    Sixteenth,
    ThirtySecond,
}

impl GridSnap {
    pub fn ticks(self) -> Tick {
        match self {
            Self::Eighth => PPQN / 2,       // 240
            Self::Sixteenth => PPQN / 4,    // 120
            Self::ThirtySecond => PPQN / 8, // 60
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Eighth => "1/8",
            Self::Sixteenth => "1/16",
            Self::ThirtySecond => "1/32",
        }
    }
}

/// Hookpad-style relative melodic idea sketcher state (tick-based so 1/32..1/2 notes mix freely).
pub struct IdeaSketcher {
    pub name: String,
    pub bar_ticks: Tick,
    pub grid_snap: GridSnap,
    pub brush_ticks: Tick,
    pub dotted: bool,
    pub function_tonic: bool,
    pub function_predom: bool,
    pub function_dom: bool,
    pub function_cadential: bool,
    /// Relative scale-degree notes `(offset_ticks, duration_ticks, degree_0_to_9)`.
    pub notes: Vec<(Tick, Tick, i8)>,
    pub counter: usize,
}

impl Default for IdeaSketcher {
    fn default() -> Self {
        Self {
            name: "my_motif_01".to_string(),
            bar_ticks: PPQN * 4,
            grid_snap: GridSnap::Sixteenth,
            brush_ticks: PPQN, // 1/4 note
            dotted: false,
            function_tonic: true,
            function_predom: false,
            function_dom: false,
            function_cadential: false,
            // Default little ascending motif: 1 - 3 - 5 - 3 (quarter notes)
            notes: vec![
                (0, PPQN, 0),
                (PPQN, PPQN, 2),
                (PPQN * 2, PPQN, 4),
                (PPQN * 3, PPQN, 2),
            ],
            counter: 1,
        }
    }
}

impl IdeaSketcher {
    pub fn set_bar_ticks(&mut self, new_bar_ticks: Tick) {
        self.bar_ticks = new_bar_ticks.max(PPQN);
        self.notes.retain(|&(off, _, _)| off < self.bar_ticks);
        for &mut (off, ref mut dur, _) in &mut self.notes {
            if off + *dur > self.bar_ticks {
                *dur = (self.bar_ticks - off).max(PPQN / 8);
            }
        }
    }

    pub fn to_fragment(&self) -> Fragment {
        let mut rel_notes: Vec<RelativeNote> = self
            .notes
            .iter()
            .map(|&(offset, duration, deg)| RelativeNote {
                offset,
                duration: duration.max(PPQN / 8),
                pitch: PitchAnchor::ScaleDegree {
                    degree: deg,
                    accidental: 0,
                },
                octave_offset: 1,
                velocity: 88,
            })
            .collect();
        rel_notes.sort_by_key(|n| n.offset);

        let mut functions = Vec::new();
        if self.function_tonic {
            functions.push(HarmonicFunction::Tonic);
        }
        if self.function_predom {
            functions.push(HarmonicFunction::Predominant);
        }
        if self.function_dom {
            functions.push(HarmonicFunction::Dominant);
        }
        if self.function_cadential {
            functions.push(HarmonicFunction::Cadential);
        }
        if functions.is_empty() {
            functions.push(HarmonicFunction::Tonic);
        }

        Fragment {
            id: self.name.trim().to_string(),
            role: VoiceRole::Melody,
            length: self.bar_ticks,
            functions,
            tension: None, // auto-computed from notes!
            notes: rel_notes,
            allow_tail_glue: true,
        }
    }
}

pub enum HookpadAction {
    PreviewNote(u8),
    ChangeBarChord(usize, Chord, HarmonicFunction),
    ModulateAt(usize, Key),
    ClearModulation(usize),
    AddFragmentToPool {
        fragment: Fragment,
        lock_at_bar: Option<usize>,
        with_variations: bool,
    },
    OutputModified,
}

/// Hookpad-inspired scale-degree color palette (1=Red, 2=Orange, 3=Gold, 4=Green, 5=Cyan, 6=Blue, 7=Violet).
pub fn scale_degree_color(degree_mod7: usize) -> Color32 {
    match degree_mod7 % 7 {
        0 => Color32::from_rgb(232, 74, 95),   // 1 (Tonic) - Crimson
        1 => Color32::from_rgb(242, 138, 56),  // 2 - Orange
        2 => Color32::from_rgb(238, 198, 67),  // 3 - Gold
        3 => Color32::from_rgb(76, 189, 122),  // 4 - Emerald
        4 => Color32::from_rgb(66, 194, 219),  // 5 (Dominant) - Cyan
        5 => Color32::from_rgb(86, 132, 232),  // 6 - Cobalt
        _ => Color32::from_rgb(168, 102, 224), // 7 (Leading) - Violet
    }
}

/// Returns the diatonic scale degree `0..7` if `midi` belongs to `key`, or `None` if chromatic.
fn midi_scale_degree(key: &Key, midi: u8) -> Option<usize> {
    let rel = (midi as i32 - key.tonic.semitone()).rem_euclid(12);
    key.mode.intervals().iter().position(|&iv| iv == rel)
}

const NOTE_LENGTHS: &[(&str, Tick)] = &[
    ("1/32", PPQN / 8), // 60
    ("1/16", PPQN / 4), // 120
    ("1/8", PPQN / 2),  // 240
    ("1/4", PPQN),      // 480
    ("1/2", PPQN * 2),  // 960
];

fn effective_note_ticks(base_ticks: Tick, dotted: bool) -> Tick {
    if dotted {
        base_ticks + base_ticks / 2
    } else {
        base_ticks
    }
}

fn auto_refine_snap(snap: &mut GridSnap, base_ticks: Tick, dotted: bool) {
    // Dotted notes need a grid at least half their base value so the following note aligns cleanly
    // (e.g., dotted 1/8 = 360 ticks aligns on 1/16 = 120 ticks; dotted 1/16 = 180 aligns on 1/32 = 60).
    let needed = if dotted { base_ticks / 2 } else { base_ticks };
    if needed < snap.ticks() {
        *snap = if needed <= PPQN / 8 {
            GridSnap::ThirtySecond
        } else {
            GridSnap::Sixteenth
        };
    }
}

/// Renders the Hookpad-style editor panel (Output Piano Roll + Melodic Idea Sketcher).
#[allow(clippy::too_many_arguments)]
pub fn draw_hookpad_panel(
    ui: &mut Ui,
    tab: &mut EditorTab,
    edit_voice: &mut VoiceRole,
    output_snap: &mut GridSnap,
    brush_ticks: &mut Tick,
    output_dotted: &mut bool,
    template: &PieceTemplate,
    comp: &mut SolvedComposition,
    selected_bar: usize,
    sketcher: &mut IdeaSketcher,
) -> Vec<HookpadAction> {
    let mut actions = Vec::new();

    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(tab, EditorTab::EditOutput, "Hookpad Output Editor");
        ui.selectable_value(tab, EditorTab::SketchIdea, "Sketch Melodic Idea -> DNA Pool");
        ui.separator();

        match *tab {
            EditorTab::EditOutput => {
                ui.label(
                    RichText::new(format!("Bar {}", selected_bar + 1))
                        .strong()
                        .color(Color32::from_rgb(100, 195, 255)),
                );
                ui.selectable_value(edit_voice, VoiceRole::Melody, "Melody");
                ui.selectable_value(edit_voice, VoiceRole::Accompaniment, "Accomp");
                ui.selectable_value(edit_voice, VoiceRole::Bass, "Bass");
                ui.separator();

                ui.label("Grid:");
                for s in [GridSnap::Eighth, GridSnap::Sixteenth, GridSnap::ThirtySecond] {
                    ui.selectable_value(output_snap, s, s.label());
                }
                ui.separator();

                ui.label("Note:");
                for &(lbl, ticks) in NOTE_LENGTHS {
                    let display = if *output_dotted {
                        format!("{lbl}.")
                    } else {
                        lbl.to_string()
                    };
                    if ui.selectable_value(brush_ticks, ticks, display).clicked() {
                        auto_refine_snap(output_snap, ticks, *output_dotted);
                    }
                }
                if ui
                    .toggle_value(output_dotted, RichText::new("Dot (.)").strong())
                    .on_hover_text("Toggle dotted notes (1.5x duration: 1/4. = 3/8, 1/8. = 3/16, etc.)")
                    .clicked()
                {
                    auto_refine_snap(output_snap, *brush_ticks, *output_dotted);
                }
                ui.label(
                    RichText::new(" (L-click: add/remove | R-click: delete)")
                        .size(10.5)
                        .color(Color32::from_rgb(145, 155, 175)),
                );
            }
            EditorTab::SketchIdea => {
                ui.label("Grid:");
                for s in [GridSnap::Eighth, GridSnap::Sixteenth, GridSnap::ThirtySecond] {
                    ui.selectable_value(&mut sketcher.grid_snap, s, s.label());
                }
                ui.separator();

                ui.label("Note:");
                for &(lbl, ticks) in NOTE_LENGTHS {
                    let display = if sketcher.dotted {
                        format!("{lbl}.")
                    } else {
                        lbl.to_string()
                    };
                    if ui
                        .selectable_value(&mut sketcher.brush_ticks, ticks, display)
                        .clicked()
                    {
                        auto_refine_snap(&mut sketcher.grid_snap, ticks, sketcher.dotted);
                    }
                }
                if ui
                    .toggle_value(&mut sketcher.dotted, RichText::new("Dot (.)").strong())
                    .on_hover_text("Toggle dotted notes (1.5x duration)")
                    .clicked()
                {
                    auto_refine_snap(
                        &mut sketcher.grid_snap,
                        sketcher.brush_ticks,
                        sketcher.dotted,
                    );
                }
                ui.separator();
                if ui.button("Clear").clicked() {
                    sketcher.notes.clear();
                }
            }
        }
    });

    ui.add_space(4.0);

    match *tab {
        EditorTab::EditOutput => {
            let eff_brush = effective_note_ticks(*brush_ticks, *output_dotted);
            draw_output_piano_roll(
                ui,
                template,
                comp,
                selected_bar,
                *edit_voice,
                *output_snap,
                eff_brush,
                &mut actions,
            );
            ui.add_space(6.0);
            draw_chord_strip(ui, template, selected_bar, &mut actions);
        }
        EditorTab::SketchIdea => {
            let eff_key = template.effective_key(selected_bar);
            draw_idea_sketcher(ui, &eff_key, template, selected_bar, sketcher, &mut actions);
        }
    }

    actions
}

#[allow(clippy::too_many_arguments)]
fn draw_output_piano_roll(
    ui: &mut Ui,
    template: &PieceTemplate,
    comp: &mut SolvedComposition,
    selected_bar: usize,
    voice: VoiceRole,
    snap: GridSnap,
    brush_ticks: Tick,
    actions: &mut Vec<HookpadAction>,
) {
    let key = template.effective_key(selected_bar);
    let key = &key;
    let slot = &template.bars[selected_bar];

    // Show 15 diatonic scale degrees (2+ octaves) centered around the voice's tessitura
    let (low_midi, _) = voice.tessitura();
    let base_oct = (low_midi as i32 / 12) - 1;
    let mut rows: Vec<(u8, usize)> = Vec::new();
    for deg in (0..15).rev() {
        let semi = key.scale_degree_to_semitones(deg, 0);
        let midi = ((base_oct + 1) * 12 + key.tonic.semitone() + semi).clamp(24, 108) as u8;
        rows.push((midi, (deg as usize) % 7));
    }

    // Determine active chord pitch classes for subtle lane highlighting
    let chord_pcs: Vec<i32> = (0..slot.chord.quality.intervals().len() as i8)
        .map(|idx| (key.tonic.semitone() + slot.chord.chord_tone_to_semitones(key, idx)).rem_euclid(12))
        .collect();

    let bar_ticks = template.time_signature.bar_ticks();
    let step_ticks = snap.ticks();
    let cols = (bar_ticks / step_ticks).max(1) as usize;
    let beat_ticks = (template.time_signature.accent_group_eighths() as Tick) * (PPQN / 2);

    let label_w = 54.0;
    let row_h = 18.0;
    let total_h = row_h * rows.len() as f32;
    let min_col_w = 22.0;
    let avail_w = ui.available_width().max(400.0);
    let grid_w = (avail_w - label_w - 8.0).max(cols as f32 * min_col_w);
    let total_w = label_w + grid_w + 4.0;
    let col_w = grid_w / cols as f32;

    egui::ScrollArea::horizontal()
        .id_salt("output_roll_scroll")
        .show(ui, |ui| {
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(total_w, total_h), Sense::click());
            let painter = ui.painter_at(rect);

            // Draw rows and chord-tone highlights
            for (r_idx, &(midi, deg)) in rows.iter().enumerate() {
                let y0 = rect.top() + r_idx as f32 * row_h;
                let row_rect = Rect::from_min_size(
                    Pos2::new(rect.left() + label_w, y0),
                    Vec2::new(grid_w, row_h),
                );

                let is_chord_tone = chord_pcs.contains(&(midi as i32 % 12));
                let bg = if is_chord_tone {
                    Color32::from_rgb(30, 36, 48)
                } else if r_idx % 2 == 0 {
                    Color32::from_rgb(22, 25, 33)
                } else {
                    Color32::from_rgb(19, 22, 29)
                };
                painter.rect_filled(row_rect, 0.0, bg);
                painter.line_segment(
                    [Pos2::new(row_rect.left(), y0), Pos2::new(row_rect.right(), y0)],
                    Stroke::new(0.5_f32, Color32::from_rgb(38, 42, 54)),
                );

                let deg_col = scale_degree_color(deg);
                let label_rect = Rect::from_min_size(
                    Pos2::new(rect.left(), y0),
                    Vec2::new(label_w - 2.0, row_h),
                );
                painter.rect_filled(
                    label_rect,
                    2.0,
                    Color32::from_rgba_unmultiplied(
                        deg_col.r() / 4,
                        deg_col.g() / 4,
                        deg_col.b() / 4,
                        220,
                    ),
                );
                painter.text(
                    label_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("{} {}", deg + 1, midi_to_name(midi)),
                    egui::FontId::monospace(10.5),
                    if is_chord_tone {
                        Color32::WHITE
                    } else {
                        Color32::from_rgb(165, 175, 195)
                    },
                );
            }

            // Vertical grid lines (beat > eighth > 16th/32nd)
            for c in 0..=cols {
                let x = rect.left() + label_w + c as f32 * col_w;
                let tick = c as Tick * step_ticks;
                let (w, col) = if tick % beat_ticks == 0 {
                    (1.2_f32, Color32::from_rgb(70, 80, 104))
                } else if tick % (PPQN / 2) == 0 {
                    (0.7_f32, Color32::from_rgb(46, 52, 68))
                } else {
                    (0.45_f32, Color32::from_rgb(31, 35, 46))
                };
                painter.line_segment(
                    [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                    Stroke::new(w, col),
                );
            }

            // Draw existing notes for this bar & voice
            if let Some(bar) = comp.tracks.get(&voice).and_then(|v| v.get(selected_bar)) {
                for n in &bar.notes {
                    if let Some((r_idx, _)) = rows
                        .iter()
                        .enumerate()
                        .min_by_key(|(_, (m, _))| (*m as i32 - n.midi as i32).abs())
                    {
                        let x0 =
                            rect.left() + label_w + (n.offset as f32 / step_ticks as f32) * col_w;
                        let w = ((n.duration as f32 / step_ticks as f32) * col_w).max(8.0);
                        let y0 = rect.top() + r_idx as f32 * row_h + 1.5;
                        let note_rect = Rect::from_min_size(
                            Pos2::new(x0 + 1.0, y0),
                            Vec2::new((w - 2.0).max(6.0), row_h - 3.0),
                        );
                        let deg = midi_scale_degree(key, n.midi);
                        let col = deg
                            .map(scale_degree_color)
                            .unwrap_or(Color32::from_rgb(200, 200, 210));
                        painter.rect_filled(note_rect, 3.0, col);
                        painter.rect_stroke(
                            note_rect,
                            3.0,
                            Stroke::new(1.0_f32, Color32::from_rgb(18, 20, 26)),
                        );

                        if note_rect.width() >= 14.0 {
                            let badge = deg
                                .map(|d| format!("{}", d + 1))
                                .unwrap_or_else(|| midi_to_name(n.midi));
                            painter.text(
                                note_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                badge,
                                egui::FontId::proportional(10.0),
                                Color32::from_rgb(15, 18, 24),
                            );
                        }
                    }
                }
            }

            // Handle left-click (toggle add/remove) & right-click (delete)
            let clicked_pos = if response.clicked() {
                response.interact_pointer_pos().map(|p| (p, false))
            } else if response.secondary_clicked() {
                response.interact_pointer_pos().map(|p| (p, true))
            } else {
                None
            };

            if let Some((pos, right_click)) = clicked_pos {
                if pos.x >= rect.left() + label_w {
                    let col = (((pos.x - (rect.left() + label_w)) / col_w) as usize).min(cols - 1);
                    let row = (((pos.y - rect.top()) / row_h) as usize).min(rows.len() - 1);
                    let (midi, _) = rows[row];
                    let click_tick = col as Tick * step_ticks;

                    if let Some(bar) =
                        comp.tracks.get_mut(&voice).and_then(|v| v.get_mut(selected_bar))
                    {
                        let existing = bar.notes.iter().position(|n| {
                            n.midi == midi
                                && click_tick >= n.offset
                                && click_tick < n.offset + n.duration
                        });

                        if let Some(idx) = existing {
                            bar.notes.remove(idx);
                            actions.push(HookpadAction::OutputModified);
                        } else if !right_click {
                            if voice == VoiceRole::Melody {
                                bar.notes.retain(|n| n.offset != click_tick);
                            }
                            let dur = brush_ticks.min(bar_ticks.saturating_sub(click_tick));
                            bar.notes.push(MidiNoteEvent {
                                offset: click_tick,
                                duration: dur.max(PPQN / 8),
                                midi,
                                velocity: 88,
                            });
                            bar.notes.sort_by_key(|n| (n.offset, n.midi));
                            actions.push(HookpadAction::PreviewNote(midi));
                            actions.push(HookpadAction::OutputModified);
                        }
                    }
                }
            }
        });
}

fn draw_chord_strip(
    ui: &mut Ui,
    template: &PieceTemplate,
    selected_bar: usize,
    actions: &mut Vec<HookpadAction>,
) {
    let slot = &template.bars[selected_bar];
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(format!(
                "Bar {} Chord ({}):",
                selected_bar + 1,
                chord_roman_badge(&slot.chord)
            ))
            .strong()
            .size(12.0),
        );

        let presets: [(&str, Chord, HarmonicFunction); 8] = [
            ("I", Chord::new(0, ChordQuality::Major), HarmonicFunction::Tonic),
            ("ii", Chord::new(1, ChordQuality::Minor), HarmonicFunction::Predominant),
            ("iii", Chord::new(2, ChordQuality::Minor), HarmonicFunction::Tonic),
            ("IV", Chord::new(3, ChordQuality::Major), HarmonicFunction::Predominant),
            ("V", Chord::new(4, ChordQuality::Major), HarmonicFunction::Dominant),
            ("V7", Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            ("vi", Chord::new(5, ChordQuality::Minor), HarmonicFunction::Tonic),
            ("Imaj7", Chord::new(0, ChordQuality::Major7), HarmonicFunction::Tonic),
        ];

        for (label, chord, func) in presets {
            let active = slot.chord == chord;
            let btn = egui::Button::new(RichText::new(label).size(11.5).color(Color32::WHITE))
                .fill(if active {
                    Color32::from_rgb(56, 98, 150)
                } else {
                    Color32::from_rgb(38, 43, 58)
                });
            if ui.add(btn).clicked() {
                actions.push(HookpadAction::ChangeBarChord(selected_bar, chord, func));
            }
        }
    });

    ui.add_space(4.0);
    let active_key = template.effective_key(selected_bar);
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(format!(
                "Key at Bar {}: {} {:?}  |  Pivot Modulate Here:",
                selected_bar + 1,
                active_key.tonic,
                active_key.mode
            ))
            .size(11.5)
            .color(Color32::from_rgb(200, 175, 245)),
        );

        let dom_k = active_key.dominant_key();
        let rel_k = active_key.relative_key();
        let sub_k = active_key.subdominant_key();
        let med_k = active_key.chromatic_mediant_key();

        let mod_buttons = [
            (format!("+V ({})", dom_k.tonic), dom_k, Color32::from_rgb(76, 52, 112)),
            (format!("Rel ({} {:?})", rel_k.tonic, rel_k.mode), rel_k, Color32::from_rgb(64, 62, 118)),
            (format!("+IV ({})", sub_k.tonic), sub_k, Color32::from_rgb(52, 74, 108)),
            (format!("bVI ({} Maj)", med_k.tonic), med_k, Color32::from_rgb(104, 52, 86)),
        ];

        for (label, target, fill) in mod_buttons {
            let btn = egui::Button::new(RichText::new(label).size(11.0).color(Color32::WHITE))
                .fill(fill);
            if ui
                .add(btn)
                .on_hover_text("Inserts an automatic pivot chord (or V7 bridge) and modulates into this key")
                .clicked()
            {
                actions.push(HookpadAction::ModulateAt(selected_bar, target));
            }
        }

        if active_key != template.key {
            let home_btn = egui::Button::new(
                RichText::new(format!("Return Home ({})", template.key.tonic))
                    .size(11.0)
                    .color(Color32::WHITE),
            )
            .fill(Color32::from_rgb(48, 96, 78));
            if ui.add(home_btn).clicked() {
                actions.push(HookpadAction::ModulateAt(selected_bar, template.key));
            }
        }

        if slot.key_override.is_some() || slot.is_pivot {
            let clr_btn = egui::Button::new(
                RichText::new("Clear Key Change")
                    .size(11.0)
                    .color(Color32::WHITE),
            )
            .fill(Color32::from_rgb(115, 52, 52));
            if ui.add(clr_btn).clicked() {
                actions.push(HookpadAction::ClearModulation(selected_bar));
            }
        }
    });
}

fn draw_idea_sketcher(
    ui: &mut Ui,
    key: &Key,
    template: &PieceTemplate,
    selected_bar: usize,
    sketcher: &mut IdeaSketcher,
    actions: &mut Vec<HookpadAction>,
) {
    let rows: Vec<i8> = (0..10).rev().collect();
    let step_ticks = sketcher.grid_snap.ticks();
    let cols = (sketcher.bar_ticks / step_ticks).max(1) as usize;
    let beat_ticks = (template.time_signature.accent_group_eighths() as Tick) * (PPQN / 2);

    let label_w = 54.0;
    let row_h = 20.0;
    let total_h = row_h * rows.len() as f32;
    let min_col_w = 22.0;
    let avail_w = ui.available_width().max(400.0);
    let grid_w = (avail_w - label_w - 8.0).max(cols as f32 * min_col_w);
    let total_w = label_w + grid_w + 4.0;
    let col_w = grid_w / cols as f32;

    egui::ScrollArea::horizontal()
        .id_salt("sketcher_roll_scroll")
        .show(ui, |ui| {
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(total_w, total_h), Sense::click());
            let painter = ui.painter_at(rect);

            for (r_idx, &deg) in rows.iter().enumerate() {
                let y0 = rect.top() + r_idx as f32 * row_h;
                let row_rect = Rect::from_min_size(
                    Pos2::new(rect.left() + label_w, y0),
                    Vec2::new(grid_w, row_h),
                );
                let bg = if r_idx % 2 == 0 {
                    Color32::from_rgb(24, 27, 36)
                } else {
                    Color32::from_rgb(20, 23, 30)
                };
                painter.rect_filled(row_rect, 0.0, bg);
                painter.line_segment(
                    [Pos2::new(row_rect.left(), y0), Pos2::new(row_rect.right(), y0)],
                    Stroke::new(0.5_f32, Color32::from_rgb(40, 44, 58)),
                );

                let deg_col = scale_degree_color((deg as usize) % 7);
                let label_rect = Rect::from_min_size(
                    Pos2::new(rect.left(), y0),
                    Vec2::new(label_w - 2.0, row_h),
                );
                painter.rect_filled(
                    label_rect,
                    2.0,
                    Color32::from_rgba_unmultiplied(
                        deg_col.r() / 3,
                        deg_col.g() / 3,
                        deg_col.b() / 3,
                        220,
                    ),
                );
                let oct_mark = if deg >= 7 { "'" } else { "" };
                painter.text(
                    label_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("deg {}{}", (deg % 7) + 1, oct_mark),
                    egui::FontId::monospace(10.5),
                    Color32::WHITE,
                );
            }

            for c in 0..=cols {
                let x = rect.left() + label_w + c as f32 * col_w;
                let tick = c as Tick * step_ticks;
                let (w, col) = if tick % beat_ticks == 0 {
                    (1.2_f32, Color32::from_rgb(70, 80, 104))
                } else if tick % (PPQN / 2) == 0 {
                    (0.7_f32, Color32::from_rgb(46, 52, 68))
                } else {
                    (0.45_f32, Color32::from_rgb(31, 35, 46))
                };
                painter.line_segment(
                    [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                    Stroke::new(w, col),
                );
            }

            // Draw sketched relative notes
            for &(off, dur, deg) in &sketcher.notes {
                if let Some(r_idx) = rows.iter().position(|&d| d == deg) {
                    let x0 = rect.left() + label_w + (off as f32 / step_ticks as f32) * col_w;
                    let w = ((dur as f32 / step_ticks as f32) * col_w).max(8.0);
                    let y0 = rect.top() + r_idx as f32 * row_h + 1.5;
                    let note_rect = Rect::from_min_size(
                        Pos2::new(x0 + 1.0, y0),
                        Vec2::new((w - 2.0).max(6.0), row_h - 3.0),
                    );
                    let col = scale_degree_color((deg as usize) % 7);
                    painter.rect_filled(note_rect, 3.0, col);
                    if note_rect.width() >= 14.0 {
                        painter.text(
                            note_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            format!("{}", (deg % 7) + 1),
                            egui::FontId::proportional(10.5),
                            Color32::from_rgb(15, 18, 24),
                        );
                    }
                }
            }

            if response.clicked() || response.secondary_clicked() {
                let right = response.secondary_clicked();
                if let Some(pos) = response.interact_pointer_pos() {
                    if pos.x >= rect.left() + label_w {
                        let col =
                            (((pos.x - (rect.left() + label_w)) / col_w) as usize).min(cols - 1);
                        let row = (((pos.y - rect.top()) / row_h) as usize).min(rows.len() - 1);
                        let deg = rows[row];
                        let click_tick = col as Tick * step_ticks;

                        if let Some(idx) = sketcher
                            .notes
                            .iter()
                            .position(|&(o, d, g)| g == deg && click_tick >= o && click_tick < o + d)
                        {
                            sketcher.notes.remove(idx);
                        } else if !right {
                            sketcher.notes.retain(|&(o, _, _)| o != click_tick);
                            let eff_brush =
                                effective_note_ticks(sketcher.brush_ticks, sketcher.dotted);
                            let dur = eff_brush
                                .min(sketcher.bar_ticks.saturating_sub(click_tick))
                                .max(PPQN / 8);
                            sketcher.notes.push((click_tick, dur, deg));
                            let semi = key.scale_degree_to_semitones(deg, 0);
                            let midi = (72 + key.tonic.semitone() + semi).clamp(36, 108) as u8;
                            actions.push(HookpadAction::PreviewNote(midi));
                        }
                    }
                }
            }
        });

    ui.add_space(6.0);
    let preview_frag = sketcher.to_fragment();
    let est_tension = preview_frag.effective_tension().overall;

    ui.horizontal_wrapped(|ui| {
        ui.label("Idea ID:");
        ui.add(egui::TextEdit::singleline(&mut sketcher.name).desired_width(130.0));
        ui.checkbox(&mut sketcher.function_tonic, "Tonic");
        ui.checkbox(&mut sketcher.function_predom, "Predom");
        ui.checkbox(&mut sketcher.function_dom, "Dom");
        ui.checkbox(&mut sketcher.function_cadential, "Cad");
        ui.label(
            RichText::new(format!("Est. Tension: {:.2}", est_tension))
                .color(Color32::from_rgb(245, 198, 70)),
        );

        if ui
            .button(format!("+ Add & Lock Bar {}", selected_bar + 1))
            .clicked()
        {
            let frag = sketcher.to_fragment();
            sketcher.counter += 1;
            sketcher.name = format!("my_motif_{:02}", sketcher.counter);
            actions.push(HookpadAction::AddFragmentToPool {
                fragment: frag,
                lock_at_bar: Some(selected_bar),
                with_variations: false,
            });
        }
        if ui
            .button("+ Add + 4 Variations")
            .on_hover_text(
                "Adds your motif plus Inversion, Octave Lift, Ornamented, and Retrograde variations",
            )
            .clicked()
        {
            let frag = sketcher.to_fragment();
            sketcher.counter += 1;
            sketcher.name = format!("my_motif_{:02}", sketcher.counter);
            actions.push(HookpadAction::AddFragmentToPool {
                fragment: frag,
                lock_at_bar: Some(selected_bar),
                with_variations: true,
            });
        }
    });
}
