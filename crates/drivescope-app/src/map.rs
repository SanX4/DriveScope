//! The map: the sunburst, the treemap and the drive gauge behind them, with their animation, pointer and keys.
use crate::chart::{self, Frame};
use crate::format::{self, plural};
use crate::morph::{self, Morph, Shape, Span, Way};
use crate::rows::Row;
use crate::sunburst::{self, Arc, Move, Radii};
use crate::tree::{BigFile, Kind, Tree};
use crate::treemap::{self, Rect};
use crate::window::{rgb, sync, Busy, View, Window, FOLDERS, MAP};
use crate::{paths, Label, MapRow};
use slint::{ComponentHandle, Image, SharedPixelBuffer, SharedString, TimerMode};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The narrowest arc worth clicking, measured along the middle of its ring.
const MIN_ARC_PX: f64 = 9.0;
/// Milliseconds between two looks at whether a movement is over. The pictures themselves are made once per frame shown.
const LOOK: u64 = 15;
/// The part of a movement after which the names come back: all but settled.
const NEAR: f64 = 0.62;
pub type Picture = SharedPixelBuffer<slint::Rgba8Pixel>;

pub enum Motion {
    /// The gauge moving to another value.
    Gauge { from: f64, to: f64 },
    /// The sunburst going from one state to another, over the drive's gauge when that was there before.
    Sunburst { morph: Morph, gauge: Option<f64> },
    /// The treemap fading in.
    Tiles,
    /// `tile` is where one treemap sits inside the other; `into` says the new folder was a tile of the old map,
    /// otherwise the old folder is a tile of the new one.
    Zoom { old: Vec<Arc>, rects: Vec<Rect>, tile: Option<Rect>, into: bool },
}
pub struct Anim {
    motion: Motion,
    started: Instant,
    length: Duration,
}
impl Anim {
    /// The part of the time that has passed.
    fn part(&self) -> f64 {
        (self.started.elapsed().as_secs_f64() / self.length.as_secs_f64()).min(1.0)
    }
}

/// The scan's largest files that sit directly in `folder`. Online-only files take no space on this PC.
pub fn files_in<'a>(tree: &Tree, folder: usize, results: &'a [Row]) -> impl Iterator<Item = &'a Row> {
    let here = paths::key(&tree.path(folder));
    results.iter().filter(move |f| paths::key(&paths::parent(&f.path)) == here)
}
fn big_files(v: &View, tree: &Tree, folder: usize) -> Vec<BigFile> {
    files_in(tree, folder, &v.results).filter(|f| !f.cloud).map(|f| BigFile { name: f.name.clone(), path: f.path.clone(), size: f.size.unwrap_or(0) }).collect()
}
/// The arc of the folder `was`, or the first one that can be opened.
fn focus_on(arcs: &[Arc], was: usize) -> Option<usize> {
    arcs.iter().position(|a| a.tile.kind == Kind::Folder && a.tile.index == was).or_else(|| arcs.iter().position(Arc::can_act))
}

impl Window {
    // ---------- geometry ----------
    /// The chart in window units, and the sunburst in it.
    fn radii(&self) -> (f64, f64, Radii) {
        let ui = self.ui();
        let (w, h) = (ui.get_chart_width() as f64, ui.get_chart_height() as f64);
        (w, h, sunburst::radii(w.min(h), self.view.borrow().rings, 4.0, 0.26, 38.0))
    }
    fn layout(&self, folder: usize) -> (Vec<Arc>, Vec<Rect>) {
        let (w, h, r) = self.radii();
        let v = self.view.borrow();
        let Some(tree) = &v.tree else { return (vec![], vec![]) };
        let files = big_files(&v, tree, folder);
        if v.sunburst {
            let min: Vec<f64> = (1..=v.rings).map(|ring| sunburst::MIN_ANGLE.max(MIN_ARC_PX / r.mid(ring).max(1.0))).collect();
            return (sunburst::arcs(tree, folder, &files, &min), vec![]);
        }
        let arcs = treemap::tiles(tree, folder, &files);
        let rects = treemap::layout(&arcs.iter().map(|a| a.tile.size as f64).collect::<Vec<_>>(), w, h);
        (arcs, rects)
    }

    // ---------- drawing ----------
    /// Shows the map as it is now. While it moves, the window asks for a picture itself, once per frame.
    pub fn draw(&self) {
        let ui = self.ui();
        if ui.get_moving() {
            return;
        }
        if let Some(picture) = self.picture(None) {
            ui.set_chart(Image::from_rgba8_premultiplied(picture));
        }
    }
    /// The next picture of a moving map.
    pub fn frame(&self) -> Image {
        {
            let mut v = self.view.borrow_mut();
            let dt = v.lit_at.replace(Instant::now()).map_or(0.0, |t| t.elapsed().as_secs_f64());
            self.shine(&mut v, dt);
        }
        // Two pictures take turns: making a new one costs as much as drawing it. The window still shows the last one, so
        // the one before that is free.
        let (last, free) = self.frames.take();
        let next = self.picture(free);
        self.frames.set((next.clone(), last));
        next.map(Image::from_rgba8_premultiplied).unwrap_or_default()
    }
    /// Moves the light on the arcs on by `dt` seconds; whether it still has a way to go.
    fn shine(&self, v: &mut View, dt: f64) -> bool {
        let want = chart::lights(&v.arcs, v.lit);
        let time = if self.still.get() { 0.0 } else { self.time(|t| t.get_map_light()) as f64 / 1000.0 };
        morph::glow(&mut v.glow, &want, dt, time)
    }
    /// The map as it is now, drawn into `old` if that has the right size.
    fn picture(&self, old: Option<Picture>) -> Option<Picture> {
        let ui = self.ui();
        let (w, h, r) = self.radii();
        let v = self.view.borrow();
        if v.tab != MAP {
            return None;
        }
        let scale = ui.window().scale_factor() as f64;
        // A round chart needs no more than its square, in whole pixels.
        let side = (w.min(h) * scale + 0.01).floor();
        let (pw, ph) = if v.sunburst || v.tree.is_none() { (side as u32, side as u32) } else { ((w * scale).round() as u32, (h * scale).round() as u32) };
        // Drawn straight into the picture that is shown, so no frame copies its pixels.
        let old = old.filter(|p| (p.width(), p.height()) == (pw, ph));
        let used = old.is_some();
        let mut picture = old.unwrap_or_else(|| Picture::new(pw, ph));
        let mut pm = tiny_skia::PixmapMut::from_bytes(picture.make_mut_bytes(), pw, ph)?;
        if used {
            pm.data_mut().fill(0);
        }
        let palette = self.palette.borrow();
        let mut frame = Frame { cx: pw as f64 / 2.0, cy: ph as f64 / 2.0, r: Radii { outer: r.outer * scale, centre: r.centre * scale, width: r.width * scale, ..r }, scale, palette: &palette };
        let part = v.anim.as_ref().map_or(1.0, Anim::part);
        let focus = v.focus.filter(|_| v.keyboard);
        let all = Rect { x: 0.0, y: 0.0, w, h };
        match v.anim.as_ref().map(|a| &a.motion) {
            Some(Motion::Gauge { from, to }) => chart::gauge(&mut pm, &frame, from + (to - from) * (1.0 - (1.0 - part).powi(3)), 1.0),
            _ if v.tree.is_none() => chart::gauge(&mut pm, &frame, v.gauge, 1.0),
            Some(Motion::Sunburst { morph, gauge }) => {
                if let Some(share) = gauge {
                    chart::gauge(&mut pm, &frame, *share, (1.0 - part * 2.5).max(0.0) as f32);
                }
                let (shapes, rings) = morph.at(part);
                frame.r = morph::radii(frame.r, rings);
                chart::shapes(&mut pm, &frame, &shapes, ((part - 0.6) / 0.4).max(0.0) as f32);
            }
            Some(Motion::Tiles) => chart::tiles(&mut pm, &frame, &v.arcs, &v.rects, |r| r, morph::spring(part) as f32, &[], None),
            Some(Motion::Zoom { old, rects, tile, into }) => {
                // `at` runs from the outer map (0) to the folder inside it (1).
                let t = morph::spring(part);
                let at = if *into { t } else { 1.0 - t };
                let (outer, inner) = if *into { ((old, rects), (&v.arcs, &v.rects)) } else { ((&v.arcs, &v.rects), (old, rects)) };
                let tile = tile.unwrap_or(all);
                let seen = all.toward(tile, at);
                let holder = all.carry(seen, tile);
                chart::tiles(&mut pm, &frame, outer.0, outer.1, |r| all.carry(seen, r), 1.0 - at as f32, &[], None);
                chart::tiles(&mut pm, &frame, inner.0, inner.1, |r| holder.carry(all, r), at as f32, &[], None);
            }
            None if v.sunburst => {
                let rest = morph::rest(&v.arcs, v.node.unwrap_or(0), &palette);
                chart::map(&mut pm, &frame, &v.arcs, &chart::lit_shapes(&palette, &v.arcs, rest, &v.glow), &v.glow, focus);
            }
            None => chart::tiles(&mut pm, &frame, &v.arcs, &v.rects, |r| r, 1.0, &v.glow, focus),
        }
        Some(picture)
    }
    /// Has the middle take its new words quietly, as the movement that brings them is under way.
    fn hush(&self) {
        self.ui().set_centre_on(self.still.get());
    }
    fn animate(self: &Rc<Self>, motion: Motion, ms: i64) {
        // Movement nobody sees is not worth drawing.
        if self.still.get() || self.view.borrow().tab != MAP {
            self.halt();
            return self.draw();
        }
        self.view.borrow_mut().anim = Some(Anim { motion, started: Instant::now(), length: Duration::from_millis(ms.max(1) as u64) });
        self.ui().set_labels_on(false);
        self.run();
    }
    /// Has the window draw the map once per frame until nothing on it moves.
    fn run(self: &Rc<Self>) {
        if self.ui().get_moving() {
            return;
        }
        self.view.borrow_mut().lit_at = Some(Instant::now());
        self.ui().set_moving(true);
        let w = self.clone();
        self.timer.start(TimerMode::Repeated, Duration::from_millis(LOOK), move || {
            let (part, settled) = {
                let mut v = w.view.borrow_mut();
                let part = v.anim.as_ref().map_or(1.0, Anim::part);
                if part >= 1.0 {
                    v.anim = None;
                }
                (part, !w.shine(&mut v, 0.0))
            };
            if part >= 0.2 {
                w.ui().set_centre_on(true);
            }
            if part >= NEAR {
                w.ui().set_labels_on(true);
            }
            if part >= 1.0 && settled {
                w.halt();
                if w.view.borrow().stale { w.map() } else { w.draw() }
            }
        });
    }
    /// Ends every movement of the map at once.
    pub fn halt(&self) {
        self.timer.stop();
        {
            let mut v = self.view.borrow_mut();
            v.anim = None;
            let want = chart::lights(&v.arcs, v.lit);
            v.glow = want;
        }
        self.frames.take();
        self.ui().set_moving(false);
        self.ui().set_centre_on(true);
        self.ui().set_labels_on(true);
    }
    /// What is on screen now, and how many rings fill it, to move on from.
    fn seen(&self) -> (Vec<Shape>, f64) {
        let v = self.view.borrow();
        match &v.anim {
            Some(a) => match &a.motion {
                Motion::Sunburst { morph, .. } => morph.at(a.part()),
                _ => (vec![], v.rings as f64),
            },
            None => {
                let palette = self.palette.borrow();
                let rest = morph::rest(&v.arcs, v.node.unwrap_or(0), &palette);
                (chart::lit_shapes(&palette, &v.arcs, rest, &v.glow), v.rings as f64)
            }
        }
    }
    /// A length of time from the theme, in milliseconds.
    fn time(&self, of: impl Fn(&crate::T) -> i64) -> i64 {
        of(&self.ui().global::<crate::T>())
    }
    fn turn_gauge(self: &Rc<Self>, to: f64, ms: i64) {
        let from = std::mem::replace(&mut self.view.borrow_mut().gauge, to);
        self.animate(Motion::Gauge { from, to }, ms);
    }

    // ---------- the gauge ----------
    /// How full the drive is, while there is no map.
    pub fn idle_gauge(self: &Rc<Self>) {
        let ui = self.ui();
        if self.view.borrow().tree.is_some() || self.view.borrow().busy == Busy::Scan {
            return;
        }
        let used = self.view.borrow().drive().map(|d| d.total.saturating_sub(d.free) as f64 / d.total.max(1) as f64);
        ui.set_centre_size(used.map_or(SharedString::new(), |u| format::percent(u).into()));
        ui.set_centre_name(if used.is_some() { "used" } else { "" }.into());
        ui.set_centre_hint(SharedString::new());
        self.turn_gauge(used.unwrap_or(0.0), self.time(|t| t.get_gauge_turn()));
    }
    /// A running scan: files counted, and an estimate of how far it is when one can be made.
    pub fn counting(self: &Rc<Self>, files: u64) {
        let ui = self.ui();
        ui.set_centre_size(format::count(files).into());
        ui.set_centre_name("files".into());
        ui.set_centre_hint(SharedString::new());
        let to = {
            let v = self.view.borrow();
            let used = v.drive().map_or(1, |d| d.total.saturating_sub(d.free)).max(1);
            // Bytes found against bytes in use: only a guess, so it never claims to be finished.
            let guess = v.stats.as_ref().filter(|_| v.full && v.scope.is_none()).map(|s| (s.bytes as f64 / used as f64).min(0.98));
            ui.set_progress(guess.map_or(-1.0, |g| g.max(v.gauge)) as f32);
            guess.unwrap_or(0.0).max(v.gauge)
        };
        self.turn_gauge(to, self.time(|t| t.get_slow()));
    }

    // ---------- what the window says ----------
    /// The map and everything beside it, for the folder shown.
    pub fn map(self: &Rc<Self>) {
        self.drawn.set(self.room());
        if self.refit() {
            return;
        }
        let at = self.view.borrow().node.unwrap_or(0);
        let (arcs, rects) = self.layout(at);
        {
            let mut v = self.view.borrow_mut();
            if arcs.len() != v.arcs.len() {
                (v.lit, v.focus) = (None, None);
            }
            (v.arcs, v.rects, v.stale) = (arcs, rects, false);
        }
        self.beside();
        self.draw();
    }
    fn beside(&self) {
        self.labels();
        self.map_rows();
        self.centre();
        self.map_note();
    }
    fn labels(&self) {
        let (w, h, r) = self.radii();
        let v = self.view.borrow();
        let labels = if v.sunburst {
            v.arcs.iter().filter(|a| a.tile.kind != Kind::More).filter_map(|a| {
                let text = if a.tile.kind == Kind::Files { "Files" } else { a.tile.name.as_str() };
                let want = text.chars().count() as f64 * 7.4 + 8.0;
                let fit = chart::label_width(a, &r, want, 15.0)?;
                let (angle, d) = ((a.start + a.end) / 2.0, r.mid(a.ring));
                Some(Label { x: (w / 2.0 + d * angle.sin() - fit / 2.0) as f32, y: (h / 2.0 - d * angle.cos() - 9.0) as f32, w: fit as f32, text: format::name(text), more: SharedString::new(), centred: true })
            }).collect()
        } else {
            v.arcs.iter().zip(&v.rects).filter(|(_, r)| r.readable()).map(|(a, r)| Label {
                x: r.x.round() as f32 + 9.0, y: r.y.round() as f32 + 6.0, w: r.w as f32 - 20.0, text: format::name(&a.tile.name),
                more: format!("{} · {}", format::size(a.tile.size), format::percent(a.share)).into(), centred: false,
            }).collect()
        };
        sync(&self.models.labels, labels);
    }
    fn spoken(v: &View, i: usize) -> String {
        let a = &v.arcs[i];
        let inside = a.parent.and_then(|p| v.arcs.get(p)).map_or(String::new(), |p| format!(", in {}", p.tile.name));
        format!("{}, {}, {}{}{inside}", a.tile.name, format::size(a.tile.size), format::percent(a.share), if a.tile.partial { ", partial contents" } else { "" })
    }
    /// The middle of the sunburst and the line at the bottom: the folder, or the arc under the pointer or the keyboard.
    fn centre(&self) {
        let (ui, (_, _, r)) = (self.ui(), self.radii());
        let v = self.view.borrow();
        ui.set_centre_width(if v.tree.is_some() { r.centre * 1.6 } else { (r.outer * 1.2).min(self.palette.borrow().gauge * 1.6) } as f32);
        ui.set_lit(v.lit.map_or(-1, |i| i as i32));
        let Some(tree) = &v.tree else { return };
        let node = &tree.nodes[v.node.unwrap_or(0)];
        let shown = v.lit.or(v.focus.filter(|_| v.keyboard)).filter(|i| *i < v.arcs.len());
        let (name, size, hint) = match shown {
            Some(i) => (v.arcs[i].tile.name.clone(), v.arcs[i].tile.size, format!("{} of {}", format::percent(v.arcs[i].share), node.name)),
            None => (node.name.to_string(), node.size, node.parent.map_or(String::new(), |p| format!("Up to {}", tree.nodes[p as usize].name))),
        };
        ui.set_centre_name(format::name(&name));
        ui.set_centre_size(format::size(size).into());
        ui.set_centre_hint(hint.into());
        ui.set_hint(shown.map_or(SharedString::new(), |i| {
            let t = &v.arcs[i].tile;
            let does = match t.kind {
                Kind::Folder => format!(". Opens {}", tree.path(t.index)),
                Kind::File => format!(". Shows {} in Explorer", t.path),
                _ => String::new(),
            };
            format!("{}{does}", Window::spoken(&v, i)).into()
        }));
        ui.set_chart_spoken(match shown {
            Some(i) => Window::spoken(&v, i),
            None => format!("{} of {}, {}, {}. Use the arrow keys to move, Enter to open, Escape to go up.", if v.sunburst { "Sunburst map" } else { "Folder map" }, tree.path(v.node.unwrap_or(0)), format::size(node.size), plural(node.files, "file")),
        }.into());
    }
    fn map_rows(&self) {
        let (ui, v) = (self.ui(), self.view.borrow());
        ui.set_has_map(v.tree.is_some());
        ui.set_sunburst(v.sunburst);
        ui.set_rings(v.rings as i32);
        ui.set_map_empty(match (&v.tree, v.busy, v.done()) {
            (Some(_), ..) | (_, Busy::Scan, _) => "",
            (_, _, Some(_)) => "This scan has no folder map. Run a Full scan to make one.",
            _ => "Run a Full scan to see a map of this drive.",
        }.into());
        if v.tree.is_none() {
            ui.set_chart_spoken(if v.busy == Busy::Scan { "The map appears when the scan finishes." } else { "Drive usage" }.into());
        }
        // Ring 1 is exactly this folder, so the list and the map always agree.
        let first: Vec<(usize, &Arc)> = v.arcs.iter().enumerate().filter(|(_, a)| a.ring == 1).collect();
        let most = first.iter().map(|(_, a)| a.share).fold(0.0, f64::max).max(1e-9);
        sync(&self.models.rows, first.into_iter().map(|(i, a)| {
            let does = match a.tile.kind { Kind::Folder => ". Opens the folder", Kind::File => ". Shows the file in Explorer", _ => "" };
            let palette = self.palette.borrow();
            let colour = palette.contrast.map_or_else(|| chart::mix(palette.hue(a.tile.kind, a.branch), [255; 3], 0.12), |c| c.text);
            MapRow {
                arc: i as i32, spoken: format!("{}{does}", Window::spoken(&v, i)).into(), name: format::name(&a.tile.name), size: format::size(a.tile.size).into(), share: format::percent(a.share).into(),
                part: (a.share / most) as f32, colour: rgb(colour), opens: a.can_act(), partial: a.tile.partial,
            }
        }).collect());
    }
    fn map_note(&self) {
        let (ui, v) = (self.ui(), self.view.borrow());
        let Some(tree) = &v.tree else { return ui.set_map_note(SharedString::new()) };
        let size = format::size(tree.nodes[v.node.unwrap_or(0)].size);
        let least = format::size(tree.least);
        let dash = if v.arcs.iter().any(|a| a.tile.partial) { " A dashed edge means the folder was not fully read." } else { "" };
        ui.set_map_note(if v.arcs.is_empty() {
            "This folder has no files in the scan.".into()
        } else if v.sunburst {
            let rings = v.arcs.iter().map(|a| a.ring).max().unwrap_or(1) as u64;
            format!("{} in {} for {size}. Folders under {least} and arcs too thin to click are grouped; the Folders tab lists everything.{dash}", plural(v.arcs.len() as u64, "arc"), plural(rings, "ring"))
        } else {
            let out = v.rects.iter().filter(|r| !r.shown()).count() as u64;
            let small = match out { 0 => String::new(), 1 => " 1 more is too small to draw: the Folders tab lists it.".into(), n => format!(" {} more are too small to draw: the Folders tab lists them.", format::count(n)) };
            format!("{} for {size}. Folders under {least} are grouped as smaller folders.{small}{dash}", plural(v.arcs.len() as u64 - out, "tile"))
        }.into());
    }

    // ---------- using it ----------
    /// Plays the finished map in.
    pub fn reveal_map(self: &Rc<Self>) {
        if self.view.borrow().tree.is_some() {
            let gauge = Some(self.view.borrow().gauge);
            self.hush();
            self.unfold(gauge, self.time(|t| t.get_map_reveal()));
        } else {
            self.idle_gauge();
        }
    }
    /// The map of a drive chosen again, or its gauge when it has none.
    pub fn return_map(self: &Rc<Self>) {
        if self.view.borrow().tree.is_some() {
            self.hush();
            self.unfold(None, self.time(|t| t.get_map_style()));
        } else {
            self.idle_gauge();
        }
    }
    fn unfold(self: &Rc<Self>, gauge: Option<f64>, ms: i64) {
        let motion = {
            let v = self.view.borrow();
            if v.sunburst { Motion::Sunburst { morph: Morph::unfold(morph::rest(&v.arcs, v.node.unwrap_or(0), &self.palette.borrow()), v.rings as f64), gauge } } else { Motion::Tiles }
        };
        self.animate(motion, ms);
    }
    /// Shows another folder of the scan on the map.
    pub fn open(self: &Rc<Self>, folder: usize) {
        {
            let v = self.view.borrow();
            if v.tree.as_ref().is_none_or(|t| folder >= t.nodes.len()) || matches!(v.busy, Busy::Browse | Busy::Work | Busy::Clean) {
                return;
            }
        }
        let was = self.view.borrow().node.unwrap_or(0);
        if folder == was {
            return;
        }
        let (arcs, rects) = self.layout(folder);
        let (now, filled) = self.seen();
        let motion = {
            let mut v = self.view.borrow_mut();
            let place = |list: &[Arc], which: usize| list.iter().position(|a| a.tile.kind == Kind::Folder && a.tile.index == which);
            let (inward, outward) = (place(&v.arcs, folder), place(&arcs, was));
            let motion = if v.sunburst {
                // Going up several folders at once, the old one goes into the arc it lies in.
                let up = || v.tree.as_ref().and_then(|t| t.trail(was).into_iter().rev().find_map(|f| place(&arcs, f)));
                let way = match inward {
                    Some(i) => Way::In(Span::of(&v.arcs[i])),
                    None => up().map_or(Way::Same, |i| Way::Out(Span::of(&arcs[i]))),
                };
                let rings = v.rings as f64;
                Motion::Sunburst { morph: Morph::new(now, morph::rest(&arcs, folder, &self.palette.borrow()), way, (filled, rings)), gauge: None }
            } else {
                Motion::Zoom { tile: inward.and_then(|i| v.rects.get(i).copied()).or(outward.and_then(|i| rects.get(i).copied())), old: std::mem::take(&mut v.arcs), rects: std::mem::take(&mut v.rects), into: inward.is_some() }
            };
            // With the keyboard, going up lands on the folder just left, and going in on its largest folder.
            v.focus = if v.keyboard { focus_on(&arcs, was) } else { None };
            (v.arcs, v.rects, v.lit) = (arcs, rects, None);
            v.glow.clear();
            // The Folders tab follows the map, so a folder it had read in full is let go.
            (v.node, v.page, v.detail) = (Some(folder), 0, None);
            v.trail.clear();
            v.selected.clear();
            motion
        };
        self.beside();
        self.crumbs();
        self.controls();
        self.hush();
        self.animate(motion, self.time(|t| t.get_map_open()));
    }
    pub fn act(self: &Rc<Self>, arc: usize) {
        let target = {
            let v = self.view.borrow();
            let Some(a) = v.arcs.get(arc) else { return };
            match a.tile.kind {
                Kind::Folder => Ok(a.tile.index),
                Kind::File => Err(a.tile.path.clone()),
                _ => return,
            }
        };
        match target {
            Ok(folder) => self.open(folder),
            Err(path) => self.reveal(path),
        }
    }
    pub fn up(self: &Rc<Self>) -> bool {
        let parent = {
            let v = self.view.borrow();
            v.tree.as_ref().and_then(|t| t.nodes[v.node.unwrap_or(0)].parent)
        };
        if let Some(p) = parent {
            self.open(p as usize);
        }
        parent.is_some()
    }
    pub fn light(self: &Rc<Self>, arc: Option<usize>) {
        {
            let mut v = self.view.borrow_mut();
            if v.lit == arc || v.anim.is_some() {
                return;
            }
            v.lit = arc;
        }
        self.centre();
        if self.still.get() {
            self.halt();
            self.draw();
        } else {
            self.run();
        }
    }
    /// The arc under a point of the chart; `Err(true)` for the middle of the sunburst.
    pub fn at(&self, x: f32, y: f32) -> Result<usize, bool> {
        let (w, h, r) = self.radii();
        let v = self.view.borrow();
        if !v.sunburst {
            return v.rects.iter().position(|t| t.shown() && t.holds(x as f64, y as f64)).ok_or(false);
        }
        let (dx, dy) = (x as f64 - w / 2.0, y as f64 - h / 2.0);
        sunburst::hit(&v.arcs, &r, dx, dy).ok_or(dx.hypot(dy) < r.centre)
    }
    pub fn key(self: &Rc<Self>, key: &str) -> bool {
        if key == "up" {
            return self.up();
        }
        let next = {
            let v = self.view.borrow();
            let Some(at) = v.focus.filter(|i| *i < v.arcs.len()) else {
                drop(v);
                self.focus(true);
                return true;
            };
            if key == "open" {
                drop(v);
                self.act(at);
                return true;
            }
            if v.sunburst {
                let step = match key { "left" => Move::Left, "right" => Move::Right, "in" => Move::In, "out" => Move::Out, "home" => Move::Home, _ => Move::End };
                sunburst::neighbour(&v.arcs, at, step)
            } else {
                let can = |i: usize| v.arcs[i].can_act() && v.rects[i].shown();
                match key {
                    "home" => (0..v.arcs.len()).find(|i| can(*i)),
                    "end" => (0..v.arcs.len()).rev().find(|i| can(*i)),
                    _ => {
                        let (dx, dy) = match key { "left" => (-1.0, 0.0), "right" => (1.0, 0.0), "in" => (0.0, -1.0), _ => (0.0, 1.0) };
                        treemap::neighbour(&v.rects, can, at, dx, dy)
                    }
                }
            }
        };
        let Some(next) = next else { return false };
        {
            let mut v = self.view.borrow_mut();
            (v.focus, v.keyboard, v.lit) = (Some(next), true, None);
        }
        self.centre();
        self.draw();
        true
    }
    pub fn focus(&self, on: bool) {
        {
            let mut v = self.view.borrow_mut();
            v.keyboard = on;
            if on && v.focus.is_none() {
                v.focus = v.arcs.iter().position(Arc::can_act);
            }
        }
        self.centre();
        self.draw();
    }
    /// Brings a moving map up to date without stopping it: just as a finished scan's map unfolds, its room changes and the
    /// lists around it fill. False when no map is moving. What cannot change on the way is laid out when it ends.
    fn refit(&self) -> bool {
        let at = {
            let v = self.view.borrow();
            match v.anim.as_ref().map(|a| &a.motion) {
                None | Some(Motion::Gauge { .. }) => return false,
                Some(_) => v.node.unwrap_or(0),
            }
        };
        let (arcs, rects) = self.layout(at);
        {
            let mut v = self.view.borrow_mut();
            let (sunburst, rings) = (v.sunburst, v.rings as f64);
            if let Some(a) = &mut v.anim {
                match &mut a.motion {
                    Motion::Sunburst { morph, gauge: Some(_) } if sunburst => *morph = Morph::unfold(morph::rest(&arcs, at, &self.palette.borrow()), rings),
                    Motion::Tiles => {}
                    _ => {
                        v.stale = true;
                        return true;
                    }
                }
            }
            (v.arcs, v.rects) = (arcs, rects);
        }
        self.beside();
        true
    }
    /// The chart's size and the display's scale.
    fn room(&self) -> (f32, f32, f32) {
        let ui = self.ui();
        (ui.get_chart_width(), ui.get_chart_height(), ui.window().scale_factor())
    }
    /// Called for the width and again for the height: the second call finds the map already in its new size.
    pub fn resized(self: &Rc<Self>) {
        self.apply_zoom();
        if self.view.borrow().tab == MAP && self.drawn.get() != self.room() {
            self.map();
        }
    }
    pub fn set_sunburst(self: &Rc<Self>, on: bool) {
        {
            let mut v = self.view.borrow_mut();
            if v.sunburst == on {
                return;
            }
            (v.sunburst, v.lit, v.focus) = (on, None, None);
        }
        self.halt();
        self.save_view();
        self.map();
        self.unfold(None, self.time(|t| t.get_map_style()));
    }
    pub fn set_rings(self: &Rc<Self>, n: usize) {
        let n = n.clamp(1, sunburst::MAX_DEPTH);
        if n == self.view.borrow().rings {
            return;
        }
        let (now, filled) = self.seen();
        self.view.borrow_mut().rings = n;
        self.save_view();
        self.halt();
        self.map();
        let next = {
            let v = self.view.borrow();
            morph::rest(&v.arcs, v.node.unwrap_or(0), &self.palette.borrow())
        };
        self.animate(Motion::Sunburst { morph: Morph::new(now, next, Way::Same, (filled, n as f64)), gauge: None }, self.time(|t| t.get_map_rings()));
    }

    /// The folders above the view: the way down to the folder shown.
    pub fn crumbs(&self) {
        let v = self.view.borrow();
        let crumb = |index: i32, name: &str, spoken: &str, here: bool| crate::Crumb { index, name: format::name(name), spoken: spoken.into(), here };
        let mut out = Vec::new();
        if v.tab == FOLDERS && (v.detail.is_some() || v.node.is_some()) {
            out.push(crumb(-1, "All folders", "All folders", false));
        }
        if v.detail.is_some() && v.tab == FOLDERS {
            let all: Vec<usize> = (0..v.trail.len()).collect();
            out.extend(short_trail(&all).into_iter().map(|(i, whole)| crumb(i as i32, if whole { crate::history::base_name(v.trail[i].trim_end_matches('\\')) } else { "…" }, &v.trail[i], i + 1 == v.trail.len())));
        } else if let Some(t) = v.tree.as_ref().filter(|_| v.tab == MAP || (v.tab == FOLDERS && v.node.is_some())) {
            let at = v.node.unwrap_or(0);
            out.extend(short_trail(&t.trail(at)).into_iter().map(|(i, whole)| crumb(i as i32, if whole { &t.nodes[i].name } else { "…" }, &t.path(i), i == at)));
        }
        sync(&self.models.crumbs, out);
    }
}

/// The folders to show above the map, and whether each shows its name. A long path keeps its drive and its last two
/// folders; "…" opens the folder just above those.
fn short_trail(trail: &[usize]) -> Vec<(usize, bool)> {
    let n = trail.len();
    if n <= 4 {
        return trail.iter().map(|&i| (i, true)).collect();
    }
    vec![(trail[0], true), (trail[n - 3], false), (trail[n - 2], true), (trail[n - 1], true)]
}

#[cfg(test)]
mod tests {
    use super::short_trail;

    #[test]
    fn long_paths_keep_the_drive_and_the_last_two_folders() {
        assert_eq!(short_trail(&[0, 3, 7, 9]), [(0, true), (3, true), (7, true), (9, true)]);
        assert_eq!(short_trail(&[0, 3, 7, 9, 12, 15]), [(0, true), (9, false), (12, true), (15, true)]);
        assert!(short_trail(&[]).is_empty());
    }
}
