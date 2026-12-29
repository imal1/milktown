//! One immutable source for both pages. The writing document, its selection
//! and its viewport stay in the editor while file monitoring continues.
use super::*;

#[derive(Default)]
pub struct PlainPane {
    pub page: Page,
    pub area: Rect,
    media: Media,
}

pub(super) struct Comparison {
    doc: Document,
    path: Option<PathBuf>,
    rendered: PlainPane,
    source: PlainPane,
}

impl Editor {
    /// The visible preview and Markdown pages with their window-space bounds.
    pub fn plain_pages(&self) -> Option<(&PlainPane, &PlainPane)> {
        self.plain_compare
            .as_ref()
            .map(|view| (&view.rendered, &view.source))
    }

    pub(super) fn comparing(&self) -> bool {
        self.plain_compare.is_some() && self.overlay.dialog.is_none()
    }

    pub(super) fn plain_command_enabled(&self, id: &str) -> bool {
        matches!(
            id,
            "plain-compare"
                | "escape"
                | "close"
                | "new"
                | "new-tab"
                | "new-window"
                | "fullscreen"
                | "zoom-in"
                | "zoom-out"
                | "actual"
        ) || menus::APP
            .iter()
            .chain(menus::WINDOW)
            .chain(menus::HELP)
            .any(|item| item.id == id)
    }

    pub(super) fn open_plain_compare(&mut self) {
        self.doc.unmark();
        self.stop_quick();
        self.field = None;
        self.drag = None;
        self.side.keyboard = false;
        self.side.pending_keys.clear();
        self.overlay.stats = false;
        self.hover.clear();
        self.tooltip = None;
        self.tip_pending = false;
        self.plain_compare = Some(Box::new(Comparison {
            doc: self.doc.read_only_snapshot(),
            path: self.file.path.clone(),
            rendered: PlainPane::default(),
            source: PlainPane::default(),
        }));
    }

    pub(super) fn close_plain_compare(&mut self, w: &mut Window) {
        if let Some(mut view) = self.plain_compare.take() {
            for pane in [&mut view.rendered, &mut view.source] {
                pane.media.clear();
                pane.media.tick(w);
            }
            self.reset_blink();
        }
    }
}

impl Comparison {
    pub(super) fn draw(
        &mut self,
        b: &mut Brush,
        screen: Rect,
        theme: &Theme,
        prefs: &Prefs,
        zoom: f32,
    ) {
        let mut prefs = prefs.clone();
        prefs.set("online", false);
        let mid = (screen.w * 0.5).floor();
        let bar = 30.;
        let h = screen.h - bar;
        self.rendered.area = Rect::new(0., bar, mid, h);
        self.source.area = Rect::new(mid, bar, screen.w - mid, h);
        b.fill(Rect::new(mid, bar, 47., h), theme.block);
        for (source, pane, title) in [
            (false, &mut self.rendered, prefs.tr("Preview", "排版")),
            (true, &mut self.source, prefs.tr("Markdown", "原文")),
        ] {
            let area = pane.area;
            b.center(Rect::new(area.x, 0., area.w, bar), title, 13., theme.fg);
            let mut engine = Typesetter {
                window: b.w,
                doc: &self.doc,
                theme,
                prefs: &prefs,
                mode: Modes {
                    source,
                    zoom,
                    ..Modes::default()
                },
                media: &mut pane.media,
                path: self.path.as_deref(),
            };
            // The text is frozen. Reuse both pages for ordinary redraws.
            if !pane.page.matches_layout(&engine, area.w) {
                pane.page = engine.build(area.w);
            }
            pane.page.paint(
                b,
                &self.doc,
                theme,
                PaintOptions {
                    area,
                    offset: (area.x, area.y),
                    is_focused: false,
                    blink: false,
                    matches: &[],
                    spelling: &[],
                    field: false,
                },
            );
        }
        let border = mix(theme.bg, theme.fg, 0.15);
        b.fill(Rect::new(0., bar - 1., screen.w, 1.), border);
        b.fill(Rect::new(mid, bar, 1., h), border);
    }
}
