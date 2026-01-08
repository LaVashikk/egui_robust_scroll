use egui::{Align, Color32, Context, Id, IdMap, LayerId, Order, Rect, Sense, Ui, UiBuilder};

/// Internal state for the scroll area, persisted between frames.
#[derive(Clone, Default)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
struct ScrollState {
    /// Cached heights of items by their ID.
    heights: IdMap<f32>,
    /// The available width from the last frame.
    /// Used to invalidate the cache if the width changes (which might affect item heights).
    last_width: f32,
    /// The index of the first visible item.
    first_visible_index: usize,
    jump_to_index: Option<usize>,
    jump_to_bottom: bool,
}

impl ScrollState {
    fn load(ctx: &Context, id: Id) -> Self {
        #[cfg(feature = "persistence")]
        {
            ctx.data_mut(|d| d.get_persisted(id)).unwrap_or_default()
        }
        #[cfg(not(feature = "persistence"))]
        {
            ctx.data(|d| d.get_temp(id)).unwrap_or_default()
        }
    }

    fn save(self, ctx: &Context, id: Id) {
        #[cfg(feature = "persistence")]
        {
            ctx.data_mut(|d| d.insert_persisted(id, self));
        }
        #[cfg(not(feature = "persistence"))]
        {
            ctx.data_mut(|d| d.insert_temp(id, self));
        }
    }
}


/// A virtual scroll area that robustly handles items with varying and unknown heights.
///
/// Unlike standard virtual lists which often require fixed heights or behave erratically
/// with large variable-height items, this widget lazily measures items and caches their heights.
/// It also supports "anchors" to visualize and jump to specific items on the scrollbar.
pub struct RobustVirtualScroll<'a> {
    id: Id,
    default_row_height: f32,
    over_scan: f32,
    anchor_indices: Vec<usize>,
    anchor_tooltip: Option<Box<dyn Fn(usize) -> String + 'a>>,
    anchor_color: Color32,
}

impl<'a> RobustVirtualScroll<'a> {
    /// Create a new `RobustVirtualScroll` with a unique ID.
    pub fn new(id: Id) -> Self {
        Self {
            id,
            default_row_height: 20.0,
            over_scan: 300.0,
            anchor_indices: Vec::new(),
            anchor_tooltip: None,
            anchor_color: Color32::from_rgb(255, 100, 100),
        }
    }

    /// Set the estimated default height for items that haven't been measured yet.
    /// Default is 20.0.
    pub fn default_row_height(mut self, height: f32) -> Self {
        self.default_row_height = height;
        self
    }

    /// Set the overscan distance in pixels.
    /// Items within this distance above and below the viewport will be rendered.
    /// Default is 300.0.
    pub fn over_scan(mut self, over_scan: f32) -> Self {
        self.over_scan = over_scan;
        self
    }

    /// Set the indices to be marked with anchors on the scrollbar.
    ///
    /// # Arguments
    /// * `indices` - An iterator of item indices to mark.
    /// * `tooltip_fn` - A function that returns the tooltip text for a given index.
    pub fn anchors(
        mut self,
        indices: impl IntoIterator<Item = usize>,
        tooltip_fn: impl Fn(usize) -> String + 'a,
    ) -> Self {
        self.anchor_indices = indices.into_iter().collect();
        self.anchor_indices.sort_unstable();
        self.anchor_tooltip = Some(Box::new(tooltip_fn));
        self
    }

    /// Set the color of the anchor markers.
    pub fn anchor_color(mut self, color: Color32) -> Self {
        self.anchor_color = color;
        self
    }

    /// Clear cached heights and reset state.
    pub fn clear_cache(ctx: &Context, id: Id) {
        ctx.data_mut(|d| d.remove::<ScrollState>(id));
    }

    /// Programmatically jump to a specific item index.
    pub fn jump_to(ctx: &Context, id: Id, index: usize) {
        let mut state = ScrollState::load(ctx, id);
        state.jump_to_index = Some(index);
        state.save(ctx, id);
        ctx.request_repaint();
    }

    /// Jump to the bottom of the list
    pub fn jump_to_bottom(ctx: &Context, id: Id) {
        let mut state = ScrollState::load(ctx, id);

        state.jump_to_bottom = true;
        state.jump_to_index = None;

        state.save(ctx, id);
        ctx.request_repaint();
    }

    /// Display the virtual scroll area.
    ///
    /// # Arguments
    /// * `ui` - The egui Ui to render into.
    /// * `count` - The total number of items.
    /// * `id_fn` - A function that returns a unique `Id` for each item index.
    /// * `item_ui` - A function that renders the item at the given index.
    pub fn show<IdFn, ItemUiFn>(
        self,
        ui: &mut Ui,
        count: usize,
        mut id_fn: IdFn,
        mut item_ui: ItemUiFn,
    ) where
        IdFn: FnMut(usize) -> Id,
        ItemUiFn: FnMut(&mut Ui, usize),
    {
        let avail_width = ui.available_width();
        let mut state = ScrollState::load(ui.ctx(), self.id);

        // Invalidate cache if width changes significantly, as text wrapping changes height.
        if (state.last_width - avail_width).abs() > 1.0 {
            state.last_width = avail_width;
            // Maintain position if not already jumping
            if state.jump_to_index.is_none() {
                state.jump_to_index = Some(state.first_visible_index);
            }
            state.heights.clear();
        }

        // 1. Calculate cumulative offsets based on cached or default heights.
        let mut y_offsets = Vec::with_capacity(count);
        let mut current_y = 0.0;
        for i in 0..count {
            y_offsets.push(current_y);
            let item_id = id_fn(i);
            let h = *state
                .heights
                .get(&item_id)
                .unwrap_or(&self.default_row_height);
            current_y += h;
        }
        let total_estimated_height = current_y;

        let clip_rect = ui.clip_rect();
        let min_visible_y = clip_rect.top() - ui.min_rect().top() - self.over_scan;
        let max_visible_y = clip_rect.bottom() - ui.min_rect().top() + self.over_scan;

        // 2. Determine visible range.
        let (start_index, end_index) = if let Some(jump_idx) = state.jump_to_index {
            let start = jump_idx.saturating_sub(1).min(count.saturating_sub(1));
            // Render a chunk around the target to ensure we measure enough context
            let end = (jump_idx + 15).min(count);
            (start, end)
        } else {
            let start = y_offsets
                .partition_point(|&y| y < min_visible_y)
                .saturating_sub(1);
            let end = y_offsets.partition_point(|&y| y < max_visible_y).min(count);
            (start, end)
        };

        // Spacer before visible items
        ui.add_space(y_offsets.get(start_index).copied().unwrap_or(0.0));
        let mut changed_heights = false;

        // 3. Render visible items and update heights.
        for i in start_index..end_index {
            let item_id = id_fn(i);
            let prev_height = *state
                .heights
                .get(&item_id)
                .unwrap_or(&self.default_row_height);

            ui.push_id(item_id, |ui| {
                let response = ui.scope(|ui| item_ui(ui, i));
                let rect = response.response.rect;
                let real_height = rect.height() + ui.spacing().item_spacing.y;

                // --- DEBUG VISUALIZATION START ---
                #[cfg(debug_assertions)]
                {
                    if ui.input(|i| i.modifiers.alt) {
                        let painter = ui.painter();
                        painter.rect_stroke(rect, 0.0, (1.0, Color32::RED), egui::StrokeKind::Middle);

                        let cached = state.heights.get(&item_id).copied().unwrap_or(-1.0);
                        painter.text(
                            rect.right_top(),
                            egui::Align2::RIGHT_TOP,
                            format!("Idx: {}\nReal: {:.1}\nCache: {:.1}", i, real_height, cached),
                            egui::FontId::monospace(10.0),
                            Color32::YELLOW,
                        );
                    }
                }

                if state.jump_to_index == Some(i) {
                    ui.scroll_to_rect(rect, Some(Align::TOP));
                    state.jump_to_index = None;
                }

                if (real_height - prev_height).abs() > 0.1 {
                    state.heights.insert(item_id, real_height);
                    changed_heights = true;
                }
            });
        }

        // Spacer after visible items
        let bottom_item_y = y_offsets.get(end_index).unwrap_or(&total_estimated_height);
        ui.add_space((total_estimated_height - bottom_item_y).max(0.0));

        if state.jump_to_bottom {
            ui.scroll_to_cursor(Some(Align::BOTTOM));
            state.jump_to_bottom = false;
        }

        // 4. Background measurement (Smart Caching).
        // If we haven't measured everything, measure a batch of unmeasured items off-screen.
        if state.heights.len() < count {
            let mut background_ui = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(
                ui.cursor().min,
                egui::vec2(avail_width, f32::INFINITY),
            )));
            background_ui.set_invisible();

            let batch_size = 200;
            let mut measured_in_batch = 0;

            // Iterate cyclically starting from the end of the visible range
            for i in (0..count).cycle().skip(end_index).take(count) {
                let item_id = id_fn(i);
                if let std::collections::hash_map::Entry::Vacant(e) = state.heights.entry(item_id) {
                    background_ui.push_id(item_id, |ui| {
                        let response = ui.scope(|ui| item_ui(ui, i));
                        let real_height =
                            response.response.rect.height() + ui.spacing().item_spacing.y;
                        e.insert(real_height);
                        changed_heights = true;
                    });
                    measured_in_batch += 1;
                    if measured_in_batch >= batch_size {
                        break;
                    }
                }
            }
            if measured_in_batch > 0 {
                // Request repaint to continue measuring in the next frame
                ui.ctx().request_repaint();
            }
        }

        // 5. Smart Anchor Rendering
        if !self.anchor_indices.is_empty() && total_estimated_height > 0.0 {
            self.render_anchors(
                ui,
                clip_rect,
                &y_offsets,
                total_estimated_height,
                &mut state,
            );
        }

        state.first_visible_index = start_index;

        // Persist state
        state.save(ui.ctx(), self.id);

        if changed_heights {
            ui.ctx().request_repaint();
        }
    }

    fn render_anchors(
            &self,
            ui: &mut Ui,
            clip_rect: Rect,
            y_offsets: &[f32],
            total_estimated_height: f32,
            state: &mut ScrollState,
        ) {
            let foreground_layer_id = LayerId::new(Order::Foreground, self.id);
            let painter = ui.ctx().layer_painter(foreground_layer_id);

            let style = ui.style();
            let scroll_style = &style.spacing.scroll;
            let is_floating = scroll_style.floating;

            let content_right_edge = ui.max_rect().right();
            let outer_margin = scroll_style.bar_outer_margin;
            // let inner_margin = scroll_style.bar_inner_margin;

            // Right edge of the scrollbar itself (regardless of width)
            let bar_right_edge = if is_floating {
                // Floating bar is drawn INSIDE the content (with margin from the edge)
                content_right_edge - outer_margin
            } else {
                // TODO: probably broken rn
                content_right_edge - outer_margin
            };

            let target_width = scroll_style.bar_width;
            let min_width = if is_floating { scroll_style.floating_width } else { target_width };

            let detect_rect = Rect::from_min_max(
                egui::pos2(bar_right_edge - target_width - style.interaction.interact_radius, clip_rect.top()),
                egui::pos2(bar_right_edge + style.interaction.interact_radius, clip_rect.bottom()),
            );

            let hovered = ui.rect_contains_pointer(detect_rect);

            let t = ui.ctx().animate_bool_with_time(
                self.id.with("anim_width"),
                hovered || !is_floating,
                style.animation_time
            );

            if is_floating && t <= 0.0 && min_width <= 0.0 {
                return;
            }

            // Current scrollbar width
            let current_width = egui::lerp(min_width..=target_width, t);

            // rendering
            let screen_rect = ui.ctx().screen_rect();
            let mut anchor_ui = ui.new_child(UiBuilder::new().layer_id(foreground_layer_id));
            anchor_ui.set_clip_rect(Rect::from_min_max(
                 egui::pos2(screen_rect.left(), clip_rect.top()),
                 egui::pos2(screen_rect.right(), clip_rect.bottom())
            ));

            let visible_height = clip_rect.height();

            for &idx in &self.anchor_indices {
                if idx >= y_offsets.len() { continue; }

                let item_y = y_offsets[idx];
                let relative_y = item_y / total_estimated_height;

                if !relative_y.is_finite() { continue; }

                let screen_y = clip_rect.top() + relative_y * visible_height;
                let marker_rect = Rect::from_min_max(
                    egui::pos2(bar_right_edge - current_width, screen_y - 2.0),
                    egui::pos2(bar_right_edge, screen_y + 2.0),
                );

                // Interactivity
                let marker_id = self.id.with("anchor").with(idx);
                let response = anchor_ui.interact(marker_rect.expand(2.0), marker_id, Sense::click());

                if response.clicked() {
                    state.jump_to_index = Some(idx);
                    ui.ctx().request_repaint();
                }

                let mut color = self.anchor_color;
                if response.hovered() {
                    color = Color32::WHITE;
                    if let Some(tooltip_fn) = &self.anchor_tooltip {
                        response.on_hover_ui(|ui| { ui.label(tooltip_fn(idx)); });
                    }
                }

                let alpha = if is_floating { t } else { 1.0 };
                painter.rect_filled(marker_rect, 2.0, color.gamma_multiply(alpha));
            }
        }
}
