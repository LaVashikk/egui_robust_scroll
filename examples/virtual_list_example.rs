use eframe::{NativeOptions, egui};
use egui::{CentralPanel, Color32, CornerRadius, Frame, Id, Margin, RichText, ScrollArea, Stroke};
use egui_robust_scroll::RobustVirtualScroll;

pub fn main() -> eframe::Result<()> {
    // Data Generation
    let mut items: Vec<String> = Vec::new();
    let huge_content = (0..500)
        .map(|i| {
            format!(
                "let x = {}; // Line {} - ensuring scroll stability and performance.",
                i, i
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    let code_block_item = format!(
        "// LARGE CODE BLOCK TEST\n// This item is significantly taller than the viewport.\nfn stress_test() {{\n{}\n}}",
        huge_content
    );

    // Populate the list
    for i in 0..100 {
        if i % 15 == 0 && i > 0 {
            // Insert the massive item every 15th message to cause height spikes
            items.push(code_block_item.clone());
        } else {
            items.push(format!(
                "Message #{}. This is a standard height item to simulate regular chat content.",
                i
            ));
        }
    }

    eframe::run_simple_native(
        "Robust Virtual Scroll Example",
        NativeOptions::default(),
        move |ctx, _frame| {
            CentralPanel::default().show(ctx, |ui| {
                // Header UI
                ui.heading("Robust Virtual Scroll Demo");
                ui.label("Scroll down to see mixed content heights (20px to ~10,000px).");
                ui.label("Notice the scrollbar remains stable and accurate.");

                ui.horizontal(|ui| {
                    if ui.button("Jump to #45 (Large Item)").clicked() {
                        RobustVirtualScroll::jump_to(ui.ctx(), Id::new("my_scroll_list"), 45);
                    }
                    if ui.button("Jump to Top").clicked() {
                        RobustVirtualScroll::jump_to(ui.ctx(), Id::new("my_scroll_list"), 0);
                    }
                });

                ui.separator();

                // The Scroll Area
                ScrollArea::vertical().animated(false).show(ui, |ui| {
                    ui.set_width(ui.available_width());

                    RobustVirtualScroll::new(Id::new("my_scroll_list"))
                        // Add interactive anchors on the scrollbar for interesting items
                        .anchors([15, 30, 45, 60, 90], |index| {
                            format!("Large Block @ {}", index)
                        })
                        .anchor_color(Color32::from_rgb(100, 160, 255))
                        .show(
                            ui,
                            items.len(),
                            |i| Id::new(i), // Unique stable ID for each item
                            |ui, index| {
                                let item = &items[index];
                                render_item(ui, index, item);
                                println!("Rendering idx: {}", index);
                            },
                        );
                });
            });
        },
    )
}

/// Renders a single list item with styling and separators.
fn render_item(ui: &mut egui::Ui, index: usize, content: &str) {
    let is_large = content.len() > 200;

    // Distinguish large items visually
    let (bg_color, border_color) = if is_large {
        (ui.visuals().faint_bg_color, Color32::from_rgb(180, 60, 60))
    } else {
        (
            Color32::TRANSPARENT,
            ui.visuals().widgets.noninteractive.bg_stroke.color,
        )
    };

    Frame::new()
        .fill(bg_color)
        .inner_margin(Margin::same(10))
        .corner_radius(CornerRadius::same(6))
        .stroke(Stroke::new(1.0, border_color))
        .show(ui, |ui| {
            // Item Header
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("#{}", index))
                        .strong()
                        .color(Color32::GRAY),
                );
                if is_large {
                    ui.label(
                        RichText::new("STRESS TEST BLOCK")
                            .small()
                            .color(Color32::RED),
                    );
                }
            });

            ui.add_space(4.0);

            // Content
            if is_large {
                ui.add(egui::Label::new(RichText::new(content).monospace().size(11.0)).wrap());
            } else {
                ui.label(content);
            }
        });

    // Add a distinct separator between items to show boundary clarity
    ui.add_space(12.0);
}
