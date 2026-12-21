//! Retained help for toolbar controls. Help survives pointer/focus movement.
use eframe::egui;

#[derive(Clone, Debug, Default)]
pub(crate) struct ToolHints {
    pub open: bool,
    current: Option<(String, String)>,
}

impl ToolHints {
    pub(crate) fn attach(
        &mut self,
        response: egui::Response,
        title: &str,
        description: &str,
    ) -> egui::Response {
        if response.hovered() || response.has_focus() {
            self.current = Some((title.into(), description.into()));
        }
        response.on_hover_text(description)
    }

    pub(crate) fn show(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        egui::Window::new("Control hints")
            .id(egui::Id::new("persistent_control_hints"))
            .open(&mut open)
            .default_width(300.0)
            .resizable(true)
            .show(ctx, |ui| {
                if let Some((title, description)) = &self.current {
                    ui.heading(title);
                    ui.label(description);
                } else {
                    ui.label("Hover or focus a toolbar control to keep its hint here.");
                }
                ui.separator();
                ui.weak("The last hint remains visible while you work.");
            });
        self.open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolbar_hint_survives_focus_movement_and_has_no_document_state() {
        let ctx = egui::Context::default();
        let mut hints = ToolHints::default();
        let mut control = None;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                control = Some(ui.button("Undo"));
            });
        });
        control.unwrap().request_focus();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                hints.attach(ui.button("Undo"), "Undo", "Undo the last committed edit");
            });
        });
        assert_eq!(
            hints.current,
            Some(("Undo".into(), "Undo the last committed edit".into()))
        );
        ctx.memory_mut(|memory| memory.surrender_focus(memory.focused().unwrap()));
        hints.open = true;
        let _ = ctx.run(egui::RawInput::default(), |ctx| hints.show(ctx));
        assert_eq!(
            hints.current,
            Some(("Undo".into(), "Undo the last committed edit".into()))
        );
    }
}
