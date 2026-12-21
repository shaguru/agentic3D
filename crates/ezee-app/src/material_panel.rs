use crate::{
    egui, focus_outline, named_button, named_checkbox, named_number, named_slider, named_text,
    Command, EzeeApp, ObjectId, RichText, ACCENT,
};
use ezee_core::{
    linear_to_srgb, srgb_to_linear, Material, MaterialBlendMode, TextureColorSpace, TextureRef,
};

fn color_picker(ui: &mut egui::Ui, label: &str, linear: &mut [f32; 3]) {
    let mut display = linear.map(|v| (linear_to_srgb(v).clamp(0.0, 1.0) * 255.0).round() as u8);
    let response = ui
        .color_edit_button_srgb(&mut display)
        .on_hover_text("sRGB display color; stored as scene-linear RGB");
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::ColorButton,
            response.enabled(),
            format!("{label} picker (sRGB display)"),
        )
    });
    let response = focus_outline(response);
    if response.changed() {
        *linear = display.map(|v| srgb_to_linear(f32::from(v) / 255.0));
    }
}

impl EzeeApp {
    fn unique_material_name(&self, prefix: &str) -> String {
        if !self.scene.materials().contains_key(prefix) {
            return prefix.into();
        }
        (1u64..)
            .map(|i| format!("{prefix} {i}"))
            .find(|name| !self.scene.materials().contains_key(name))
            .expect("finite material inventory")
    }

    pub(super) fn material_panel(&mut self, ui: &mut egui::Ui, id: ObjectId) {
        ui.label(RichText::new("PBR MATERIAL").small().color(ACCENT));
        if named_button(ui.button("Reload texture assets"), "Reload texture assets").clicked() {
            self.viewport.textures.reload();
            self.status = "Texture assets will reload from disk".into();
        }
        let assigned = self.scene.object(id).ok().and_then(|o| o.material.clone());
        let names: Vec<_> = self.scene.materials().keys().cloned().collect();
        let mut chosen = None;
        let assigned_combo = egui::ComboBox::new("material_assignment", "Assigned material")
            .selected_text(assigned.as_deref().unwrap_or("Viewport clay"))
            .show_ui(ui, |ui| {
                for name in &names {
                    if focus_outline(ui.selectable_label(assigned.as_ref() == Some(name), name))
                        .clicked()
                    {
                        chosen = Some(name.clone());
                    }
                }
            });
        focus_outline(assigned_combo.response);
        if let Some(name) = chosen {
            self.execute(Command::AssignMaterial {
                object_id: id,
                material: name,
            });
        }
        let (slots, selected_faces) = self
            .scene
            .object(id)
            .map(|object| {
                (
                    object.material_slots.clone(),
                    self.scene.selection().faces.clone(),
                )
            })
            .unwrap_or_default();
        let mut slot_to_add = None;
        let mut slot_to_remove = None;
        let initial_face_slot = self.scene.object(id).ok().and_then(|object| {
            selected_faces
                .first()
                .and_then(|face_id| object.mesh.face(*face_id).ok())
                .and_then(|face| face.material_slot)
        });
        let mut face_slot = initial_face_slot.or_else(|| (!slots.is_empty()).then_some(0_u32));
        let mut assign_faces = false;
        let mut clear_faces = false;
        ui.collapsing("Face material slots", |ui| {
            if slots.is_empty() {
                ui.small("No slots. Faces use the object material fallback.");
            } else {
                for (index, name) in slots.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(format!("{index}: {name}"));
                        if named_button(
                            ui.small_button("Remove"),
                            &format!("Remove material slot {index}"),
                        )
                        .clicked()
                        {
                            slot_to_remove = Some(index as u32);
                        }
                    });
                }
            }
            let add_slot_combo = egui::ComboBox::new("material_slot_add", "Add material slot")
                .selected_text("Add material slot")
                .show_ui(ui, |ui| {
                    for name in &names {
                        if !slots.iter().any(|slot| slot == name)
                            && focus_outline(ui.selectable_label(false, name)).clicked()
                        {
                            slot_to_add = Some(name.clone());
                        }
                    }
                });
            focus_outline(add_slot_combo.response);
            if !selected_faces.is_empty() && !slots.is_empty() {
                ui.small(format!("{} selected face(s)", selected_faces.len()));
                let face_slot_combo =
                    egui::ComboBox::new("material_face_slot", "Selected face material slot")
                        .selected_text(
                            face_slot
                                .and_then(|slot| slots.get(slot as usize))
                                .map(String::as_str)
                                .unwrap_or("Choose slot"),
                        )
                        .show_ui(ui, |ui| {
                            for (index, name) in slots.iter().enumerate() {
                                if focus_outline(
                                    ui.selectable_label(face_slot == Some(index as u32), name),
                                )
                                .clicked()
                                {
                                    face_slot = Some(index as u32);
                                }
                            }
                        });
                focus_outline(face_slot_combo.response);
                ui.horizontal_wrapped(|ui| {
                    if named_button(ui.button("Assign selected faces"), "Assign selected faces")
                        .clicked()
                    {
                        assign_faces = true;
                    }
                    if named_button(
                        ui.button("Clear selected face slots"),
                        "Clear selected face slots",
                    )
                    .clicked()
                    {
                        clear_faces = true;
                    }
                });
            }
        });
        if let Some(material) = slot_to_add {
            self.execute(Command::AddMaterialSlot {
                object_id: id,
                material,
            });
        } else if let Some(slot) = slot_to_remove {
            self.execute(Command::RemoveMaterialSlot {
                object_id: id,
                slot,
            });
        } else if assign_faces {
            if let Some(slot) = face_slot {
                self.execute(Command::AssignFaceMaterial {
                    object_id: id,
                    face_ids: selected_faces.clone(),
                    slot,
                });
            }
        } else if clear_faces {
            self.execute(Command::ClearFaceMaterial {
                object_id: id,
                face_ids: selected_faces,
            });
        }
        ui.horizontal_wrapped(|ui| {
            if named_button(ui.button("New material"), "Create and assign new material").clicked() {
                let name = self.unique_material_name("Material");
                let commands = vec![
                    Command::CreateMaterial {
                        material: Material {
                            name: name.clone(),
                            ..Material::default()
                        },
                    },
                    Command::AssignMaterial {
                        object_id: id,
                        material: name,
                    },
                ];
                self.execute_commands(commands, "Create and assign material");
            }
            if named_button(
                ui.add_enabled(assigned.is_some(), egui::Button::new("Unassign")),
                "Unassign material",
            )
            .clicked()
            {
                self.execute(Command::UnassignMaterial { object_id: id });
            }
        });
        // Re-read after assignment/create so subsequent widgets show committed data.
        let Some(name) = self.scene.object(id).ok().and_then(|object| {
            object.material.clone().or_else(|| {
                self.scene
                    .selection()
                    .faces
                    .first()
                    .and_then(|face_id| object.mesh.face(*face_id).ok())
                    .and_then(|face| face.material_slot)
                    .and_then(|slot| object.material_slots.get(slot as usize))
                    .cloned()
            })
        }) else {
            return;
        };
        let Some(material) = self.scene.materials().get(&name).cloned() else {
            return;
        };
        let mut edited = self
            .material_drafts
            .get(&name)
            .cloned()
            .unwrap_or_else(|| material.clone());
        let users = self
            .scene
            .objects()
            .values()
            .filter(|o| o.material.as_deref() == Some(&name))
            .count();
        ui.small(format!(
            "Shared by {users} object(s). Updates affect every user."
        ));
        ui.horizontal(|ui| {
            let label = ui.label("Name");
            let previous = edited.name.clone();
            let response = ui
                .text_edit_singleline(&mut edited.name)
                .labelled_by(label.id);
            named_text(response, "Material name", &previous, &edited.name);
        });
        ui.horizontal(|ui| {
            ui.label("Base color");
            let mut rgb = [
                edited.base_color[0],
                edited.base_color[1],
                edited.base_color[2],
            ];
            color_picker(ui, "Base color", &mut rgb);
            edited.base_color[..3].copy_from_slice(&rgb);
        });
        ui.collapsing("Linear RGB values", |ui| {
            ui.horizontal_wrapped(|ui| {
                for (axis, v) in ["R", "G", "B"].into_iter().zip(&mut edited.base_color[..3]) {
                    let label = ui.label(axis);
                    let response = ui
                        .add(egui::DragValue::new(v).speed(0.005).range(0.0..=1.0))
                        .labelled_by(label.id);
                    named_number(response, &format!("Base color {axis}"), f64::from(*v));
                }
            });
        });
        named_slider(
            ui.add(egui::Slider::new(&mut edited.base_color[3], 0.0..=1.0).text("Opacity")),
            "Opacity",
            f64::from(edited.base_color[3]),
        );
        ui.horizontal(|ui| {
            ui.label("Blend mode");
            let response = egui::ComboBox::from_id_salt("material_blend_mode")
                .selected_text(match edited.blend_mode {
                    MaterialBlendMode::AlphaMask => "Alpha mask",
                    MaterialBlendMode::Opaque => "Opaque",
                    MaterialBlendMode::Blend => "Blend",
                })
                .show_ui(ui, |ui| {
                    focus_outline(ui.selectable_value(
                        &mut edited.blend_mode,
                        MaterialBlendMode::AlphaMask,
                        "Alpha mask",
                    ));
                    focus_outline(ui.selectable_value(
                        &mut edited.blend_mode,
                        MaterialBlendMode::Opaque,
                        "Opaque",
                    ));
                    focus_outline(ui.selectable_value(
                        &mut edited.blend_mode,
                        MaterialBlendMode::Blend,
                        "Blend",
                    ));
                });
            focus_outline(response.response);
        });
        if edited.blend_mode == MaterialBlendMode::Blend {
            named_slider(
                ui.add(egui::Slider::new(&mut edited.transmission, 0.0..=1.0).text("Transmission")),
                "Transmission",
                f64::from(edited.transmission),
            );
            ui.small(
                "Straight-through blend includes image alpha. Refraction remains unavailable.",
            );
        }
        let mut uv_action = None;
        egui::CollapsingHeader::new("Base color texture / UV0")
            .default_open(self.options.smoke_textures)
            .show(ui, |ui| {
                let mut enabled = edited.base_color_texture.is_some();
                if named_checkbox(ui.checkbox(&mut enabled, "Use image texture"), "Use image texture", enabled).changed() {
                    edited.base_color_texture = enabled.then(|| TextureRef {
                        path: String::new(), color_space: TextureColorSpace::Srgb,
                    });
                }
                if let Some(texture) = &mut edited.base_color_texture {
                    let previous = texture.path.clone();
                    let response = ui
                        .add(egui::TextEdit::singleline(&mut texture.path).hint_text("textures/albedo.png").desired_width(f32::INFINITY));
                    named_text(response, "Base color texture path", &previous, &texture.path);
                    ui.horizontal(|ui| {
                        let color_space_combo = egui::ComboBox::new("material_texture_color_space", "Texture color space")
                            .selected_text(match texture.color_space {
                                TextureColorSpace::Srgb => "sRGB",
                                TextureColorSpace::Linear => "Linear",
                            })
                            .show_ui(ui, |ui| {
                                focus_outline(ui.selectable_value(
                                    &mut texture.color_space,
                                    TextureColorSpace::Srgb,
                                    "sRGB",
                                ));
                                focus_outline(ui.selectable_value(
                                    &mut texture.color_space,
                                    TextureColorSpace::Linear,
                                    "Linear",
                                ));
                            });
                        focus_outline(color_space_combo.response);
                    });
                    if self.scene.project_path().is_none() {
                        ui.colored_label(egui::Color32::GOLD, "Save project to resolve texture files.");
                    }
                    if let Some(report) = self.viewport.textures.diagnostics.iter().find(|r| r.path == texture.path && r.color_space == texture.color_space) {
                        if let Some([w, h]) = report.dimensions {
                            ui.small(format!("Ready: {w} x {h} pixels"));
                        } else {
                            ui.colored_label(egui::Color32::GOLD, report.message.as_deref().unwrap_or(report.status));
                        }
                    }
                    ui.small("PNG/JPEG, relative to the project folder. Base color multiplies the image.");
                }
                if let Ok(object) = self.scene.object(id) {
                    ui.small(format!("UV0: {} / {} faces mapped", object.mesh.uv0.len(), object.mesh.faces.len()));
                }
                if named_button(ui.button("Apply material + box project UVs"), "Apply material and box project UVs").clicked() {
                    uv_action = Some(Command::UvBoxProject {object_id:id, tiles_per_meter:1.0});
                }
                if named_button(ui.button("Apply material + clear UVs"), "Apply material and clear UVs").clicked() {
                    uv_action = Some(Command::UvClear {object_id:id});
                }
                ui.small("Box mapping: 1 tile/meter in object space. Overlapping islands; bottom-left UV origin.");
                ui.separator();
                let mut normal_enabled = edited.normal_texture.is_some();
                if named_checkbox(
                    ui.checkbox(&mut normal_enabled, "Use normal map"),
                    "Use normal map",
                    normal_enabled,
                )
                .changed()
                {
                    edited.normal_texture = normal_enabled.then(|| TextureRef {
                        path: String::new(),
                        color_space: TextureColorSpace::Linear,
                    });
                }
                if let Some(texture) = &mut edited.normal_texture {
                    let previous = texture.path.clone();
                    let response = ui
                        .add(egui::TextEdit::singleline(&mut texture.path).hint_text("textures/normal.png").desired_width(f32::INFINITY));
                    named_text(response, "Normal map path", &previous, &texture.path);
                    ui.small("Linear tangent-space RGB; flat fallback is (0.5, 0.5, 1.0).");
                }
                let mut height_enabled = edited.height_texture.is_some();
                if named_checkbox(
                    ui.checkbox(&mut height_enabled, "Use height map"),
                    "Use height map",
                    height_enabled,
                )
                .changed()
                {
                    edited.height_texture = height_enabled.then(|| TextureRef {
                        path: String::new(),
                        color_space: TextureColorSpace::Linear,
                    });
                }
                if let Some(texture) = &mut edited.height_texture {
                    let previous = texture.path.clone();
                    let response = ui
                        .add(egui::TextEdit::singleline(&mut texture.path).hint_text("textures/height.png").desired_width(f32::INFINITY));
                    named_text(response, "Height map path", &previous, &texture.path);
                    ui.small("Linear grayscale; perturbs shading normal without moving geometry.");
                }
                if edited.normal_texture.is_some() {
                    named_slider(
                        ui.add(egui::Slider::new(&mut edited.normal_scale, 0.0..=2.0).text("Normal strength")),
                        "Normal strength",
                        f64::from(edited.normal_scale),
                    );
                }
                if edited.height_texture.is_some() {
                    named_slider(
                        ui.add(egui::Slider::new(&mut edited.height_scale, 0.0..=0.25).text("Height strength")),
                        "Height strength",
                        f64::from(edited.height_scale),
                    );
                }
            });
        named_slider(
            ui.add(egui::Slider::new(&mut edited.metallic, 0.0..=1.0).text("Metallic")),
            "Metallic",
            f64::from(edited.metallic),
        );
        named_slider(
            ui.add(egui::Slider::new(&mut edited.roughness, 0.0..=1.0).text("Roughness")),
            "Roughness",
            f64::from(edited.roughness),
        );
        named_slider(
            ui.add(
                egui::Slider::new(&mut edited.ambient_occlusion, 0.0..=1.0)
                    .text("Ambient occlusion"),
            ),
            "Ambient occlusion",
            f64::from(edited.ambient_occlusion),
        );
        ui.horizontal(|ui| {
            ui.label("Emission color");
            color_picker(ui, "Emission color", &mut edited.emission_color);
        });
        ui.horizontal(|ui| {
            let label = ui.label("Emission strength");
            let response = ui
                .add(
                    egui::DragValue::new(&mut edited.emission_strength)
                        .speed(0.01)
                        .range(0.0..=100_000.0),
                )
                .labelled_by(label.id);
            named_number(
                response,
                "Emission strength",
                f64::from(edited.emission_strength),
            );
        });
        ui.small("Picker: sRGB. Stored colors: linear. Alpha mask discards below 0.5.");
        let dirty = edited != material;
        self.material_drafts.remove(&name);
        if dirty {
            self.material_drafts.insert(name.clone(), edited.clone());
        }
        ui.horizontal_wrapped(|ui| {
            if named_button(
                ui.add_enabled(dirty, egui::Button::new("Apply material")),
                "Apply material changes",
            )
            .clicked()
            {
                self.execute(Command::SetMaterial {
                    name: name.clone(),
                    material: edited.clone(),
                });
            }
            if named_button(
                ui.add_enabled(dirty, egui::Button::new("Reset")),
                "Reset material draft",
            )
            .clicked()
            {
                self.material_drafts.remove(&name);
            }
            if named_button(ui.button("Make copy"), "Make a copy of this material").clicked() {
                let copy_name = self.unique_material_name(&format!("{name} Copy"));
                let mut copy = edited.clone();
                copy.name = copy_name.clone();
                self.execute_commands(
                    vec![
                        Command::CreateMaterial { material: copy },
                        Command::AssignMaterial {
                            object_id: id,
                            material: copy_name,
                        },
                    ],
                    "Copy and assign material",
                );
            }
        });
        if named_button(
            ui.button(format!("Delete and unassign {users} object(s)")),
            "Delete material and unassign its objects",
        )
        .clicked()
        {
            self.execute(Command::RemoveMaterial {
                name,
                unassign: true,
            });
        }
        if let Some(command) = uv_action {
            let mut commands = Vec::new();
            if dirty {
                commands.push(Command::SetMaterial {
                    name: material.name,
                    material: edited,
                });
            }
            commands.push(command);
            self.execute_commands(commands, "Apply material and UV mapping");
        }
    }
}
