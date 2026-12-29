//! Worlds of the selected instance and their backups.

use std::sync::atomic::{AtomicU64, Ordering};

use chrono::{Local, Utc};
use slint::{ComponentHandle, ModelRc, VecModel};
use vanta_core::worlds::{World, Worlds};

use super::Ctrl;
use crate::{App, AppWindow, WorldItem, format};

static SERIAL: AtomicU64 = AtomicU64::new(0);

pub fn bind(ctrl: &Ctrl, ui: &AppWindow) {
    let app = ui.global::<App>();

    app.on_refresh_worlds({
        let ctrl = ctrl.clone();
        move || {
            let Some(ui) = ctrl.ui.upgrade() else { return };
            let app = ui.global::<App>();
            app.set_worlds_loading(true);
            refresh(&ctrl, app.get_selected_id().to_string());
        }
    });

    app.on_back_up_world({
        let ctrl = ctrl.clone();
        move |world| {
            let done = format!("Backed up {world}");
            let name = world.to_string();
            run(&ctrl, &world, done, move |w| w.back_up(&name).map(drop));
        }
    });

    app.on_restore_world({
        let ctrl = ctrl.clone();
        move |world, file| {
            let done = format!("Restored {world}");
            let name = world.to_string();
            run(&ctrl, &world, done, move |w| w.restore(&name, &file));
        }
    });

    app.on_delete_world_backup({
        let ctrl = ctrl.clone();
        move |world, file| {
            let name = world.to_string();
            run(&ctrl, &world, "Backup deleted".into(), move |w| {
                w.delete_backup(&name, &file)
            });
        }
    });

    app.on_open_backups_folder({
        let ctrl = ctrl.clone();
        move || {
            let Some(ui) = ctrl.ui.upgrade() else { return };
            let id = ui.global::<App>().get_selected_id();
            let dir = ctrl.shared.launcher.paths.world_backups_dir(&id);
            let _ = std::fs::create_dir_all(&dir);
            let _ = open::that_detached(dir);
        }
    });
}

pub fn worlds(ctrl: &Ctrl, id: &str) -> Worlds {
    let l = &ctrl.shared.launcher;
    Worlds::new(
        &l.instances.dir(id),
        &l.instances.game_dir(id),
        &l.paths.world_backups_dir(id),
    )
}

/// Whether worlds of this instance are being copied or replaced right now.
pub fn is_busy(ctrl: &Ctrl, id: &str) -> bool {
    ctrl.shared.worlds_busy.lock().unwrap().as_deref() == Some(id)
}

/// Reserve the worlds of `id`, or tell the user why that is not possible now:
/// one operation at a time, and never while the game may be writing.
/// Called on the UI thread, like `launch::play`, so the two cannot interleave.
pub fn begin(ctrl: &Ctrl, id: &str, world: &str) -> bool {
    let Some(ui) = ctrl.ui.upgrade() else { return false };
    if super::launch::is_active(ctrl, id) {
        ctrl.error("Close the game first.");
        return false;
    }
    {
        let mut busy = ctrl.shared.worlds_busy.lock().unwrap();
        if busy.is_some() {
            ctrl.toast("Wait for the world backup or restore to finish");
            return false;
        }
        *busy = Some(id.to_owned());
    }
    let app = ui.global::<App>();
    app.set_worlds_busy(true);
    app.set_worlds_busy_name(world.into());
    true
}

/// Release what [`begin`] reserved.
pub fn end(ctrl: &Ctrl) {
    *ctrl.shared.worlds_busy.lock().unwrap() = None;
    ctrl.with_ui(|ui| {
        let app = ui.global::<App>();
        app.set_worlds_busy(false);
        app.set_worlds_busy_name(Default::default());
    });
}

/// Run one operation on the worlds of the selected instance.
fn run(
    ctrl: &Ctrl,
    world: &str,
    done: String,
    f: impl FnOnce(&Worlds) -> vanta_core::Result<()> + Send + 'static,
) {
    let Some(ui) = ctrl.ui.upgrade() else { return };
    let id = ui.global::<App>().get_selected_id().to_string();
    if !begin(ctrl, &id, world) {
        return;
    }
    let ctrl = ctrl.clone();
    ctrl.clone().spawn(async move {
        let w = worlds(&ctrl, &id);
        let res = tokio::task::spawn_blocking(move || f(&w)).await;
        end(&ctrl);
        match res {
            Ok(Ok(())) => ctrl.toast(done),
            Ok(Err(e)) => ctrl.error(e),
            Err(e) => ctrl.error(e),
        }
        refresh(&ctrl, id);
    });
}

/// Re-read the worlds of `id` if that instance is (still) selected.
pub fn refresh(ctrl: &Ctrl, id: String) {
    let ctrl = ctrl.clone();
    ctrl.clone().with_ui(move |ui| {
        // Checked before taking a serial: a refresh for another instance must
        // not cancel the one the page is waiting for.
        if id.is_empty() || ui.global::<App>().get_selected_id() != id.as_str() {
            return;
        }
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed) + 1;
        ctrl.clone().spawn(async move {
            let w = worlds(&ctrl, &id);
            let list = tokio::task::spawn_blocking(move || w.list())
                .await
                .unwrap_or_default();
            let rows = rows(&list);
            ctrl.with_ui(move |ui| {
                if SERIAL.load(Ordering::Relaxed) != serial {
                    return;
                }
                let app = ui.global::<App>();
                app.set_worlds(ModelRc::new(VecModel::from(rows)));
                app.set_worlds_loading(false);
            });
        });
    });
}

/// Each world, followed by its backups.
fn rows(list: &[World]) -> Vec<WorldItem> {
    let now = Utc::now();
    let mut rows = Vec::new();
    for w in list {
        let mut info = Vec::new();
        if w.exists {
            if let Some(t) = w.last_played {
                info.push(format!("Played {}", format::relative_time(t, now)));
            }
            info.push(format::megabytes(w.size));
        } else {
            info.push("Deleted, backups only".to_owned());
        }
        info.push(match w.backups.len() {
            0 => "no backups".to_owned(),
            1 => "1 backup".to_owned(),
            n => format!("{n} backups"),
        });
        rows.push(WorldItem {
            world: w.name.clone().into(),
            exists: w.exists,
            title: w.name.clone().into(),
            subtitle: info.join(" · ").into(),
            ..Default::default()
        });
        for b in &w.backups {
            let mut info = format!(
                "{} · {}",
                format::relative_time(b.created, now),
                format::megabytes(b.size)
            );
            if b.safety {
                info.push_str(" · saved before a restore");
            }
            rows.push(WorldItem {
                world: w.name.clone().into(),
                exists: w.exists,
                is_backup: true,
                file_name: b.file_name.clone().into(),
                title: b
                    .created
                    .with_timezone(&Local)
                    .format("%b %-d, %Y at %H:%M")
                    .to_string()
                    .into(),
                subtitle: info.into(),
            });
        }
    }
    rows
}
