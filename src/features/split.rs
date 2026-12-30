use super::editor;
use crate::{
    store::{OpenTab, ThemeStore, VaultStore, WorkspaceStore},
    ui::doc_render,
};
use lava_core::editor_ops::{fraction_to_source_line, source_line_to_fraction};
use nsh_base::{Editor, EditorApi};
use nsh_core::prelude::*;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
enum SplitSide {
    Editor,
    Preview,
}
struct ScrollSyncLock {
    active_side: Option<SplitSide>,
    unlock_at: Instant,
}

// Convert the scroll fraction to a logical line and back using the editor's
// actual line positions. Soft wraps and folds change these positions without
// changing the Markdown anchors. Query just the rows needed for each scroll.
struct LineLayout<'a> {
    tab: &'a OpenTab,
    api: &'a EditorApi,
    last: usize,
}
impl<'a> LineLayout<'a> {
    fn new(tab: &'a OpenTab, api: &'a EditorApi) -> Self {
        let last = tab.line_index.line_of_byte(tab.buffer_source.len());
        Self { tab, api, last }
    }
    fn y(&self, line: usize) -> Option<f32> {
        let index = &self.tab.line_index;
        let at = index.line_start_utf8(line)?;
        let caret = crate::store::editor_coords::range(&self.tab.buffer_source, index, at..at);
        Some(self.api.range_bounds(caret).first()?.bounds.origin.y.0)
    }
    fn line_at(&self, fraction: f32) -> Option<f32> {
        let top = self.y(0)?;
        let bottom = self.y(self.last)?;
        if bottom <= top {
            return None;
        }
        let target = top + fraction * (bottom - top);
        let (mut low, mut high) = (0, self.last);
        while high - low > 1 {
            let mid = low + (high - low) / 2;
            if self.y(mid)? <= target {
                low = mid;
            } else {
                high = mid;
            }
        }
        let y = self.y(low)?;
        Some(low as f32 + (target - y) / (self.y(high)? - y).max(1.))
    }
    fn fraction_at(&self, line: f32) -> Option<f32> {
        let top = self.y(0)?;
        let bottom = self.y(self.last)?;
        if bottom <= top {
            return None;
        }
        let start = self.y(line.floor() as usize)?;
        let end = self.y(line.ceil() as usize)?;
        Some(((start + (end - start) * line.fract() - top) / (bottom - top)).clamp(0., 1.))
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ScrollSync {
    ws: WorkspaceStore,
    pub editor: ComponentRef<Editor>,
    pub preview: ElementRef,
    lock: Stored<ScrollSyncLock>,
    editor_height: Stored<f32>,
    preview_height: Stored<f32>,
    viewport: Stored<f32>,
    offsets: Stored<[f32; 2]>,
}
impl ScrollSync {
    fn new(ws: WorkspaceStore) -> Self {
        Self {
            ws,
            editor: component_ref::<Editor>(),
            preview: element_ref(),
            lock: stored(ScrollSyncLock {
                active_side: None,
                unlock_at: Instant::now(),
            }),
            editor_height: stored(0.),
            preview_height: stored(0.),
            viewport: stored(0.),
            offsets: stored([0.; 2]),
        }
    }
    fn acquire(self, side: SplitSide, y: f32) -> bool {
        let old = self
            .offsets
            .with(|v| std::mem::replace(&mut v[side as usize], y));
        if (old - y).abs() < 0.1 {
            return false;
        }
        self.lock.with(|lock| {
            let now = Instant::now();
            if now < lock.unlock_at && lock.active_side != Some(side) {
                return false;
            }
            lock.active_side = Some(side);
            lock.unlock_at = now + Duration::from_millis(120);
            true
        })
    }
    pub fn preview_layout(self, height: f32) {
        self.viewport.replace(height);
    }
    pub fn content_size(self, height: f32) {
        self.preview_height.replace(height);
    }
    fn preview_extent(self) -> f32 {
        (self.preview_height.get() - self.viewport.get()).max(0.)
    }
    pub fn editor_scroll(self, y: f32, extent: f32) {
        self.editor_height.replace(extent);
        if extent <= 0. || self.preview_extent() <= 0. || !self.acquire(SplitSide::Editor, y) {
            return;
        }
        let Some(tab) = self.ws.current() else { return };
        let f = (y / extent).clamp(0., 1.);
        let fraction = self
            .editor
            .api::<EditorApi>()
            .and_then(|api| LineLayout::new(&tab, &api).line_at(f))
            .map_or(f, |line| source_line_to_fraction(&tab.anchors, line));
        self.preview.scroll_to(
            Point::new(px(0.), px(self.preview_extent() * fraction)),
            false,
        );
    }
    pub fn preview_scroll(self, e: &ScrollEvent) {
        self.content_size(e.content_size.height.0);
        self.preview_layout(e.size.height.0);
        let extent = self.preview_extent();
        if extent <= 0.
            || self.editor_height.get() <= 0.
            || !self.acquire(SplitSide::Preview, e.offset.y.0)
        {
            return;
        }
        let Some(tab) = self.ws.current() else { return };
        let f = (e.offset.y.0 / extent).clamp(0., 1.);
        if let Some(api) = self.editor.api::<EditorApi>() {
            let line = fraction_to_source_line(&tab.anchors, f);
            let fraction = LineLayout::new(&tab, &api).fraction_at(line).unwrap_or(f);
            api.set_scroll_offset(Point::new(px(0.), px(fraction * self.editor_height.get())))
        }
    }
}

pub fn split_pane(vault: VaultStore, theme: ThemeStore) -> AnyElement {
    let ratio = untracked(|| vault.device_config().window.split_ratio).clamp(0.15, 0.85);
    let sync = ScrollSync::new(vault.workspace());
    const HANDLE: &str = concat!(
        "bg-border group-hover:bg-primary group-active:bg-primary ",
        "group-focus-visible:bg-primary group-hover:w-[3px] group-active:w-[3px]",
    );
    nsh_base::h_resizable()
        .test_id("split-pane")
        .flex_1()
        .handle_accessibility_label("调整编辑和预览宽度")
        .handle_class(HANDLE)
        .on_resize(move |sizes: &Vec<Points>| {
            if let [left, right] = sizes.as_slice()
                && left.0 + right.0 > 0.
            {
                vault.set_split_ratio(left.0 / (left.0 + right.0))
            }
        })
        .child(
            nsh_base::resizable_panel()
                .size(px(1000. * ratio))
                .min_size(px(240.))
                .child(editor::source_pane(vault, Some(sync))),
        )
        .child(
            nsh_base::resizable_panel()
                .size(px(1000. * (1. - ratio)))
                .min_size(px(240.))
                .child(doc_render::pane(vault, theme, Some(sync))),
        )
        .into_element()
}
