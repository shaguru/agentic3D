//! Registry-driven Add Modifier picker. Categories never reorder an existing stack.
//!
//! Core command metadata owns membership; this module owns familiar labels,
//! aliases, and presentation order. The editor owns parameter drafts, Boolean
//! operands, validation, and scene transactions after a choice is returned.

use eframe::egui;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ModifierCategory {
    Geometry,
    Deformation,
    Transform,
    NormalsSurface,
    Boolean,
}

impl ModifierCategory {
    pub(crate) const fn id(self) -> &'static str {
        match self {
            Self::Geometry => "geometry",
            Self::Deformation => "deformation",
            Self::Transform => "transform",
            Self::NormalsSurface => "normals_surface",
            Self::Boolean => "boolean",
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Geometry => "Geometry",
            Self::Deformation => "Deformation",
            Self::Transform => "Transform",
            Self::NormalsSurface => "Normals / Surface",
            Self::Boolean => "Boolean",
        }
    }

    const fn order(self) -> u8 {
        match self {
            Self::Geometry => 10,
            Self::Deformation => 20,
            Self::Transform => 30,
            Self::NormalsSurface => 40,
            Self::Boolean => 50,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ModifierChoice {
    Bevel,
    Mirror,
    Array,
    Solidify,
    Subdivision,
    SimpleDeform,
    Transform,
    WeightedNormal,
    Boolean,
}

impl ModifierChoice {
    pub(crate) const fn type_id(self) -> &'static str {
        match self {
            Self::Bevel => "bevel",
            Self::Mirror => "mirror",
            Self::Array => "array",
            Self::Solidify => "solidify",
            Self::Subdivision => "subdivision",
            Self::SimpleDeform => "simple_deform",
            Self::Transform => "transform",
            Self::WeightedNormal => "weighted_normal",
            Self::Boolean => "boolean",
        }
    }

    pub(crate) const fn command_name(self) -> &'static str {
        match self {
            Self::Bevel => "modifier.add_bevel",
            Self::Mirror => "modifier.add_mirror",
            Self::Array => "modifier.add_array",
            Self::Solidify => "modifier.add_solidify",
            Self::Subdivision => "modifier.add_subdivision",
            Self::SimpleDeform => "modifier.add_simple_deform",
            Self::Transform => "modifier.add_transform",
            Self::WeightedNormal => "modifier.add_weighted_normal",
            Self::Boolean => "modifier.add_boolean",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ModifierCatalogEntry {
    pub choice: ModifierChoice,
    pub category: ModifierCategory,
    pub label: &'static str,
    pub aliases: &'static [&'static str],
    pub docs_id: &'static str,
    order: u8,
}

impl ModifierCatalogEntry {
    pub(crate) fn accessibility_label(self) -> String {
        format!("Add {} modifier", self.label)
    }

    fn search_text(self) -> String {
        normalize_search(
            &std::iter::once(self.label)
                .chain(self.aliases.iter().copied())
                .chain([
                    self.choice.type_id(),
                    self.choice.command_name(),
                    self.category.id(),
                    self.category.label(),
                ])
                .collect::<Vec<_>>()
                .join(" "),
        )
    }
}

type Presentation = (
    ModifierChoice,
    &'static str,
    &'static [&'static str],
    &'static str,
    u8,
);

fn presentation(type_id: &str) -> Option<Presentation> {
    Some(match type_id {
        "bevel" => (
            ModifierChoice::Bevel,
            "Bevel",
            &["Chamfer"],
            "modifier-type-bevel",
            10,
        ),
        "mirror" => (
            ModifierChoice::Mirror,
            "Mirror",
            &["Symmetry"],
            "modifier-type-mirror",
            20,
        ),
        "array" => (
            ModifierChoice::Array,
            "Array",
            &["Clone", "Copies"],
            "modifier-type-array",
            30,
        ),
        "solidify" => (
            ModifierChoice::Solidify,
            "Solidify",
            &["Shell", "Thickness"],
            "modifier-type-solidify",
            40,
        ),
        "subdivision" => (
            ModifierChoice::Subdivision,
            "Subdivision",
            &["TurboSmooth", "Smooth"],
            "modifier-type-subdivision",
            50,
        ),
        "simple_deform" => (
            ModifierChoice::SimpleDeform,
            "Simple Deform",
            &["Bend", "Twist", "Taper"],
            "modifier-type-simple-deform",
            10,
        ),
        "transform" => (
            ModifierChoice::Transform,
            "XForm",
            &["Transform"],
            "modifier-type-transform",
            10,
        ),
        "weighted_normal" => (
            ModifierChoice::WeightedNormal,
            "Weighted Normal",
            &["Weighted normals", "Smoothing"],
            "modifier-type-weighted-normal",
            10,
        ),
        "boolean" => (
            ModifierChoice::Boolean,
            "Boolean",
            &["CSG", "Union", "Difference", "Intersection"],
            "modifier-type-boolean",
            10,
        ),
        _ => return None,
    })
}

fn category_for(id: &str) -> Option<ModifierCategory> {
    match id {
        "geometry" => Some(ModifierCategory::Geometry),
        "deformation" => Some(ModifierCategory::Deformation),
        "transform" => Some(ModifierCategory::Transform),
        "normals_surface" => Some(ModifierCategory::NormalsSurface),
        "boolean" => Some(ModifierCategory::Boolean),
        _ => None,
    }
}

#[derive(Debug, Default)]
struct Catalog {
    entries: Vec<ModifierCatalogEntry>,
    unsupported: Vec<String>,
}

/// Membership comes exclusively from creation-command metadata. Unknown or
/// incompatible metadata stays visible as unavailable rather than guessing.
fn catalog_from_document(document: &serde_json::Value) -> Catalog {
    let Some(commands) = document["commands"].as_array() else {
        return Catalog {
            entries: Vec::new(),
            unsupported: vec!["Modifier catalog is unavailable.".into()],
        };
    };
    let mut entries = BTreeMap::new();
    let mut unsupported = BTreeSet::new();
    let mut inconsistent = BTreeSet::new();
    for command in commands {
        let name = command["name"].as_str().unwrap_or_default();
        if !name.starts_with("modifier.add_") {
            continue;
        }
        let metadata = &command["modifier_metadata"];
        if metadata["taxonomy_version"] != 1 || metadata["scope"] != "type" {
            unsupported.insert(format!("Unavailable modifier command: {name}"));
            continue;
        }
        let type_id = metadata["modifier_type"].as_str().unwrap_or_default();
        let Some((choice, label, aliases, docs_id, order)) = presentation(type_id) else {
            unsupported.insert(format!("Unsupported modifier type: {type_id} ({name})"));
            continue;
        };
        let Some(category) = metadata["category"].as_str().and_then(category_for) else {
            unsupported.insert(format!("{label} has an unsupported modifier category."));
            inconsistent.insert(type_id);
            continue;
        };
        let entry = ModifierCatalogEntry {
            choice,
            category,
            label,
            aliases,
            docs_id,
            order,
        };
        if entries
            .get(type_id)
            .is_some_and(|previous| previous != &entry)
        {
            unsupported.insert(format!("{label} has inconsistent modifier categories."));
            inconsistent.insert(type_id);
        } else {
            entries.insert(type_id, entry);
        }
    }
    for type_id in inconsistent {
        entries.remove(type_id);
    }
    let mut entries: Vec<_> = entries.into_values().collect();
    entries.sort_by_key(|entry| (entry.category.order(), entry.order, entry.choice.type_id()));
    Catalog {
        entries,
        unsupported: unsupported.into_iter().collect(),
    }
}

fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| catalog_from_document(ezee_core::registry_document()))
}

/// Shared read-only inventory for native workflow checks and UI consumers.
pub(crate) fn entries() -> &'static [ModifierCatalogEntry] {
    &catalog().entries
}

fn normalize_search(text: &str) -> String {
    text.to_ascii_lowercase().replace(['_', '-', '/'], " ")
}

pub(crate) fn filter_entries<'a>(
    entries: &'a [ModifierCatalogEntry],
    query: &str,
) -> Vec<&'a ModifierCatalogEntry> {
    let query = normalize_search(query);
    let words: Vec<_> = query.split_whitespace().collect();
    entries
        .iter()
        .filter(|entry| {
            let text = entry.search_text();
            words.iter().all(|word| text.contains(word))
        })
        .collect()
}

/// Show a compact, keyboard-accessible Add Modifier picker. Selection returns
/// an intent only; the caller performs its existing guarded creation workflow.
pub(crate) fn show(ui: &mut egui::Ui, enabled: bool) -> Option<ModifierChoice> {
    let enabled = enabled && ui.is_enabled();
    let popup_id = ui.make_persistent_id("modifier_catalog_popup");
    let search_id = popup_id.with("search");
    let query_id = popup_id.with("query");
    let mut query = ui
        .ctx()
        .data_mut(|data| data.get_temp::<String>(query_id).unwrap_or_default());
    let response = crate::named_button(
        ui.add_enabled(enabled, egui::Button::new("Add Modifier…")),
        "Add modifier menu",
    );
    let mut opened = false;
    if response.clicked() {
        ui.memory_mut(|memory| memory.toggle_popup(popup_id));
        opened = ui.memory(|memory| memory.is_popup_open(popup_id));
        if opened {
            query.clear();
        }
    }
    let is_open = ui.memory(|memory| memory.is_popup_open(popup_id));
    if is_open && (!enabled || !ui.input(|input| input.focused)) {
        ui.memory_mut(|memory| memory.close_popup());
    } else if is_open
        && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        ui.memory_mut(|memory| memory.close_popup());
        response.request_focus();
    }

    let mut choice = None;
    egui::popup::popup_below_widget(
        ui,
        popup_id,
        &response,
        egui::popup::PopupCloseBehavior::CloseOnClickOutside,
        |ui| {
            ui.set_min_width(230.0);
            ui.label("Add a non-destructive modifier");
            // Read these before TextEdit consumes Return. An opening Enter must
            // open the picker without also selecting its first entry.
            let searching = ui.memory(|memory| memory.has_focus(search_id));
            let (enter, down, up) = if searching && !opened {
                ui.input_mut(|input| {
                    (
                        input.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                        input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                        input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                    )
                })
            } else {
                (false, false, false)
            };
            let previous = query.clone();
            let search = crate::named_text(
                ui.add(
                    egui::TextEdit::singleline(&mut query)
                        .id(search_id)
                        .hint_text("Search modifiers"),
                ),
                "Search modifiers",
                &previous,
                &query,
            );
            if opened {
                search.request_focus();
            }
            let catalog = catalog();
            let filtered = filter_entries(&catalog.entries, &query);
            if enter {
                choice = filtered.first().map(|entry| entry.choice);
            }
            let mut category = None;
            for (index, entry) in filtered.iter().enumerate() {
                if category != Some(entry.category) {
                    if category.is_some() {
                        ui.separator();
                    }
                    ui.label(egui::RichText::new(entry.category.label()).strong());
                    category = Some(entry.category);
                }
                // Stable IDs retain keyboard focus if the query changes.
                let button = ui
                    .push_id(entry.choice.type_id(), |ui| {
                        crate::named_button(ui.button(entry.label), &entry.accessibility_label())
                            .on_hover_text(format!(
                                "{} modifier. Search aliases: {}.",
                                entry.category.label(),
                                entry.aliases.join(", ")
                            ))
                    })
                    .inner;
                if (down && index == 0) || (up && index + 1 == filtered.len()) {
                    button.request_focus();
                }
                if button.clicked() {
                    choice = Some(entry.choice);
                }
            }
            if filtered.is_empty() {
                ui.label("No matching modifiers.");
            }
            for message in &catalog.unsupported {
                ui.label(message);
            }
            ui.separator();
            ui.small("Tab / Shift+Tab: focus · Enter / Space: choose · Esc: close");
            if choice.is_some() {
                ui.memory_mut(|memory| memory.close_popup());
                response.request_focus();
            }
        },
    );
    ui.ctx().data_mut(|data| data.insert_temp(query_id, query));
    choice
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn runtime_catalog_has_exact_type_coverage_and_one_bevel_in_stable_category_order() {
        let catalog = catalog();
        assert!(catalog.unsupported.is_empty(), "{:?}", catalog.unsupported);
        assert_eq!(
            catalog
                .entries
                .iter()
                .map(|entry| entry.choice)
                .collect::<Vec<_>>(),
            [
                ModifierChoice::Bevel,
                ModifierChoice::Mirror,
                ModifierChoice::Array,
                ModifierChoice::Solidify,
                ModifierChoice::Subdivision,
                ModifierChoice::SimpleDeform,
                ModifierChoice::Transform,
                ModifierChoice::WeightedNormal,
                ModifierChoice::Boolean,
            ]
        );
        let declared: BTreeSet<_> = ezee_core::registry_document()["commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|command| command["modifier_metadata"]["scope"] == "type")
            .map(|command| {
                command["modifier_metadata"]["modifier_type"]
                    .as_str()
                    .unwrap()
            })
            .collect();
        let shown: BTreeSet<_> = catalog
            .entries
            .iter()
            .map(|entry| entry.choice.type_id())
            .collect();
        assert_eq!(
            shown, declared,
            "new core types require an explicit native presentation"
        );
        assert_eq!(
            catalog
                .entries
                .iter()
                .filter(|entry| entry.choice == ModifierChoice::Bevel)
                .count(),
            1
        );
    }

    #[test]
    fn aliases_categories_and_multiword_search_preserve_wire_identity() {
        for (query, choice) in [
            ("  SHELL ", ModifierChoice::Solidify),
            ("geometry chamfer", ModifierChoice::Bevel),
            ("TurboSmooth", ModifierChoice::Subdivision),
            ("deformation twist", ModifierChoice::SimpleDeform),
            ("simple_deform", ModifierChoice::SimpleDeform),
            ("xform", ModifierChoice::Transform),
            ("normals/surface weighted", ModifierChoice::WeightedNormal),
            ("difference", ModifierChoice::Boolean),
        ] {
            let found = filter_entries(&catalog().entries, query);
            assert_eq!(found.len(), 1, "{query}");
            assert_eq!(found[0].choice, choice);
            assert_eq!(
                found[0].choice.command_name(),
                format!("modifier.add_{}", choice.type_id())
            );
        }
        assert_eq!(filter_entries(&catalog().entries, "geometry").len(), 5);
        assert_eq!(filter_entries(&catalog().entries, "  ").len(), 9);
        assert!(filter_entries(&catalog().entries, "no such modifier").is_empty());
    }

    #[test]
    fn unknown_missing_or_inconsistent_metadata_remains_unavailable_without_guessing() {
        let descriptor = |name: &str, type_id: &str, category: &str| {
            json!({
                "name": name, "modifier_metadata": {
                    "taxonomy_version": 1, "scope": "type", "modifier_type": type_id, "category": category,
                },
            })
        };
        let document = json!({"commands": [
            descriptor("modifier.add_bevel", "bevel", "geometry"),
            descriptor("modifier.add_bevel_options", "bevel", "deformation"),
            descriptor("modifier.add_future", "future", "geometry"),
            descriptor("modifier.add_mirror", "mirror", "future"),
            {"name": "modifier.add_array"},
            {"name": "modifier.apply", "modifier_metadata": {"scope": "stack", "category": "output"}},
        ]});
        let result = catalog_from_document(&document);
        assert!(
            result.entries.is_empty(),
            "conflicting duplicate declarations cannot produce an active choice"
        );
        assert_eq!(result.unsupported.len(), 4);
        assert!(result
            .unsupported
            .iter()
            .any(|message| message.contains("future")));
        assert!(!result
            .unsupported
            .iter()
            .any(|message| message.contains("modifier.apply")));
        assert_eq!(catalog_from_document(&json!({})).unsupported.len(), 1);
    }

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn frame(
        ctx: &egui::Context,
        enabled: bool,
        events: Vec<egui::Event>,
    ) -> (egui::FullOutput, Option<ModifierChoice>) {
        let mut choice = None;
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(960.0, 720.0),
                )),
                focused: true,
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| choice = show(ui, enabled));
            },
        );
        (output, choice)
    }

    fn focused_label(output: &egui::FullOutput) -> Option<&str> {
        let tree = output.platform_output.accesskit_update.as_ref()?;
        tree.nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .and_then(|(_, node)| node.label())
    }

    fn open_with_keyboard(ctx: &egui::Context) {
        let _ = frame(ctx, true, vec![]);
        let _ = frame(ctx, true, vec![key(egui::Key::Tab)]);
        let (_, choice) = frame(ctx, true, vec![key(egui::Key::Enter)]);
        assert!(choice.is_none(), "opening Enter must never add a modifier");
        let (output, _) = frame(ctx, true, vec![]);
        assert_eq!(focused_label(&output), Some("Search modifiers"));
    }

    #[test]
    fn keyboard_search_enter_returns_one_alias_match_and_restores_named_opener() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        open_with_keyboard(&ctx);
        let (output, choice) = frame(&ctx, true, vec![egui::Event::Text("shell".into())]);
        assert!(choice.is_none());
        let tree = output.platform_output.accesskit_update.unwrap();
        assert!(tree
            .nodes
            .iter()
            .any(|(_, node)| node.label() == Some("Add Solidify modifier")));
        assert!(!tree
            .nodes
            .iter()
            .any(|(_, node)| node.label() == Some("Add Bevel modifier")));
        let (_, choice) = frame(&ctx, true, vec![key(egui::Key::Enter)]);
        assert_eq!(choice, Some(ModifierChoice::Solidify));
        let (output, choice) = frame(&ctx, true, vec![]);
        assert!(choice.is_none(), "intent is returned once");
        assert_eq!(focused_label(&output), Some("Add modifier menu"));
    }

    #[test]
    fn tab_and_space_choose_and_escape_cancels_without_leaking_the_key() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        open_with_keyboard(&ctx);
        let _ = frame(&ctx, true, vec![key(egui::Key::Tab)]);
        let (output, _) = frame(&ctx, true, vec![]);
        assert_eq!(focused_label(&output), Some("Add Bevel modifier"));
        let (_, choice) = frame(&ctx, true, vec![key(egui::Key::Space)]);
        assert_eq!(choice, Some(ModifierChoice::Bevel));
        let _ = frame(&ctx, true, vec![]);
        let (_, choice) = frame(&ctx, true, vec![key(egui::Key::Enter)]);
        assert!(choice.is_none());
        let _ = frame(&ctx, true, vec![]);
        let (_, choice) = frame(&ctx, true, vec![key(egui::Key::Escape)]);
        assert!(choice.is_none());
        assert!(
            !ctx.input(|input| input.key_pressed(egui::Key::Escape)),
            "picker owns cancellation"
        );
        let (output, _) = frame(&ctx, true, vec![]);
        assert_eq!(focused_label(&output), Some("Add modifier menu"));
    }

    #[test]
    fn no_match_enter_and_disabled_picker_cannot_return_a_choice() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        open_with_keyboard(&ctx);
        let _ = frame(&ctx, true, vec![egui::Event::Text("does not exist".into())]);
        let (_, choice) = frame(&ctx, true, vec![key(egui::Key::Enter)]);
        assert!(choice.is_none());
        let (output, choice) = frame(&ctx, false, vec![key(egui::Key::Enter)]);
        assert!(choice.is_none());
        let tree = output.platform_output.accesskit_update.unwrap();
        let opener = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Add modifier menu"))
            .unwrap();
        assert!(opener.1.is_disabled());
        assert!(!tree
            .nodes
            .iter()
            .any(|(_, node)| node.label() == Some("Search modifiers")));
    }
}
