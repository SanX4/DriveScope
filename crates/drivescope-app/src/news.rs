//! The window's side of a new version: the note that there is one, the way to it, and what it brought.
use crate::update::{self, Changes, Release};
use crate::window::{sync, tell, Busy, Window};
use crate::{format, settings, NewsLine, Updates};
use slint::{ComponentHandle, Model, ModelRc, Timer, TimerMode, VecModel};
use std::rc::Rc;
use std::time::Duration;

const NONE: i32 = 0;
const OFFERED: i32 = 1;
const COMING: i32 = 2;
/// Here and checked, waiting for the window to have nothing else to do.
const READY: i32 = 3;
const FAILED: i32 = 4;

#[derive(Default)]
pub struct Update {
    release: Option<Release>,
    bytes: Vec<u8>,
}

fn lines(news: &Changes) -> ModelRc<NewsLine> {
    let mut all = vec![];
    for (kind, list) in news {
        let way = ["Added", "Changed", "Fixed"].iter().position(|k| k == kind).map_or(1, |i| i as i32);
        all.push(NewsLine { head: true, way, title: kind.into(), text: "".into() });
        all.extend(list.iter().map(|c| NewsLine { head: false, way, title: c.title.as_str().into(), text: c.text.as_str().into() }));
    }
    let model = VecModel::default();
    sync(&model, all);
    ModelRc::new(model)
}

impl Window {
    /// At the start: what changed since the version used last, and a look for a newer one. `seen` is that version, and
    /// `known` is false for somebody who has never used DriveScope, to whom everything is new.
    pub fn start_updates(self: &Rc<Self>, seen: Option<&str>, known: bool) {
        let ui = self.ui();
        let u = ui.global::<Updates>();
        update::tidy(self.app.data_dir.clone());
        let seen = seen.and_then(update::version);
        if known && seen < update::version(update::NOW) {
            u.set_news(lines(&update::since(seen)));
            // Once the window is there to be seen, so the list can be watched coming in.
            Timer::single_shot(Duration::from_millis(600), || {
                tell(|w| {
                    let ui = w.ui();
                    let u = ui.global::<Updates>();
                    u.set_news_open(u.get_news().row_count() > 0);
                });
            });
        }
        // Every start asks, and a window that stays open asks twice a day.
        #[cfg(feature = "verify-hooks")]
        if std::env::var_os("DRIVESCOPE_TEST_UPDATE").is_none() {
            return;
        }
        let w = self.clone();
        self.update_timer.start(TimerMode::Repeated, Duration::from_secs(12 * 3600), move || w.look_for_update(false));
        self.look_for_update(false);
    }
    /// `asked` is true when the person pressed the button, and then hears the answer whatever it is.
    pub fn look_for_update(self: &Rc<Self>, asked: bool) {
        let ui = self.ui();
        let u = ui.global::<Updates>();
        if !(asked || self.prefs.get().updates) || u.get_checking() || u.get_stage() == COMING || u.get_stage() == READY {
            return;
        }
        u.set_checking(true);
        if asked {
            u.set_answer("Asking GitHub…".into());
        }
        self.work(|_| update::check(), move |w, found| {
            let ui = w.ui();
            let u = ui.global::<Updates>();
            u.set_checking(false);
            match found {
                Ok(Some(r)) => {
                    u.set_answer(format!("Version {} is available.", r.version).into());
                    u.set_version(r.version.as_str().into());
                    u.set_size(format::size(r.file.size).into());
                    u.set_offer(lines(&r.news));
                    w.update.borrow_mut().release = Some(r);
                    u.set_stage(OFFERED);
                }
                Ok(None) => {
                    u.set_answer("This is the newest version.".into());
                    u.set_stage(NONE);
                }
                // Being offline is no news unless the person asked.
                Err(e) if asked => u.set_answer(e.into()),
                Err(_) => {}
            }
        });
    }
    /// Fetches the new version, then puts it in place.
    pub fn get_update(self: &Rc<Self>) {
        let ui = self.ui();
        let u = ui.global::<Updates>();
        if u.get_stage() == READY {
            return self.finish_update();
        }
        let Some(release) = self.update.borrow().release.clone().filter(|_| u.get_stage() != COMING) else { return };
        // After a failure GitHub is asked again: the file, or what it is checked against, may have changed.
        let again = u.get_stage() == FAILED;
        u.set_stage(COMING);
        u.set_part(0.0);
        self.work(
            move |_| {
                let release = if again { update::check()?.unwrap_or(release) } else { release };
                let (mut told, size) = (0, release.file.size);
                let bytes = update::fetch(&release.file, &mut |n| {
                    let part = n * 100 / size;
                    if part > told {
                        told = part;
                        tell(move |w| w.ui().global::<Updates>().set_part(part as f32 / 100.0));
                    }
                })?;
                Ok((release, bytes))
            },
            |w, got| match got {
                Ok((release, bytes)) => {
                    *w.update.borrow_mut() = Update { release: Some(release), bytes };
                    w.ui().global::<Updates>().set_stage(READY);
                    w.finish_update();
                }
                Err(e) => w.update_failed(e),
            },
        );
    }
    fn update_failed(&self, why: String) {
        let ui = self.ui();
        let u = ui.global::<Updates>();
        u.set_problem(why.into());
        u.set_stage(FAILED);
    }
    /// Never in the middle of a scan or a cleanup: then the button waits for the person.
    fn finish_update(self: &Rc<Self>) {
        if self.view.borrow().busy != Busy::No {
            return;
        }
        // The disk may be slow, and a second press must find nothing to do.
        self.view.borrow_mut().busy = Busy::Work;
        self.controls();
        let up = std::mem::take(&mut *self.update.borrow_mut());
        let Some(r) = up.release else { return };
        self.work(
            move |app| Ok((update::replace(&app.data_dir, &r.file, &up.bytes), r)),
            |w, done| match done {
                Ok((Ok(()), _)) => {
                    let _ = slint::quit_event_loop();
                }
                other => {
                    w.view.borrow_mut().busy = Busy::No;
                    w.controls();
                    let why = match other {
                        Ok((Err(e), r)) => {
                            w.update.borrow_mut().release = Some(r);
                            e
                        }
                        Err(e) => e,
                        Ok((Ok(()), _)) => unreachable!(),
                    };
                    w.update_failed(why);
                }
            },
        );
    }
    /// The changes in this version, from Settings.
    pub fn show_news(&self) {
        let ui = self.ui();
        let u = ui.global::<Updates>();
        u.set_news(lines(&update::since(None)));
        u.set_news_open(true);
    }
    /// The version used last, and whether DriveScope was used before at all.
    pub fn last_used(&self) -> (Option<String>, bool) {
        let at = |n: &str| self.app.data_dir.join(n);
        let seen = settings::load(&at("view-settings.json")).ok().and_then(|p| p["version"].as_str().map(str::to_owned));
        (seen, ["view-settings.json", "scan-history.json", "scan-settings.json"].iter().any(|n| at(n).exists()))
    }
}
