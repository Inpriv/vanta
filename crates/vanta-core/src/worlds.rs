//! Singleplayer worlds of an instance: listing, backing up and restoring.
//!
//! Backups are plain zip files that contain the world folder, so they can also
//! be unpacked by hand. They live outside the instance directory
//! (`backups/<instance>/<world>/<time>.zip`) and survive deleting it.

use std::collections::BTreeMap;
use std::io::{BufReader, BufWriter, Write};
use std::path::{Component, Path, PathBuf};

use chrono::{DateTime, NaiveDateTime, Utc};

use crate::error::{Error, Result};

const LEVEL_FILE: &str = "level.dat";
/// Held open (and locked on Windows) by the game; recreated on load.
const LOCK_FILE: &str = "session.lock";
const TIME_FORMAT: &str = "%Y-%m-%d_%H-%M-%S";
const TIME_LEN: usize = 19;
/// Marks the copy taken automatically before a world is replaced.
const SAFETY_SUFFIX: &str = "_before-restore";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backup {
    pub file_name: String,
    pub created: DateTime<Utc>,
    pub size: u64,
    /// Taken automatically before a restore.
    pub safety: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct World {
    /// Folder name in `saves/`.
    pub name: String,
    /// `false` when only backups are left.
    pub exists: bool,
    pub size: u64,
    pub last_played: Option<DateTime<Utc>>,
    /// Newest first.
    pub backups: Vec<Backup>,
}

/// The worlds of one instance and their backups. The caller makes sure the
/// game is not running while worlds are copied or replaced.
#[derive(Clone, Debug)]
pub struct Worlds {
    saves: PathBuf,
    backups: PathBuf,
    /// Scratch space on the same filesystem as `saves`, so that swapping a
    /// restored world in is a rename.
    staging: PathBuf,
}

impl Worlds {
    pub fn new(instance_dir: &Path, game_dir: &Path, backups_dir: &Path) -> Self {
        Self {
            saves: game_dir.join("saves"),
            backups: backups_dir.to_owned(),
            staging: instance_dir.join("world-restore"),
        }
    }

    /// Worlds on disk plus deleted worlds that still have backups, most
    /// recently played first.
    pub fn list(&self) -> Vec<World> {
        let mut worlds: BTreeMap<String, World> = BTreeMap::new();
        for (name, path) in subdirs(&self.saves) {
            let level = path.join(LEVEL_FILE);
            if !level.is_file() {
                continue;
            }
            let world = World {
                exists: true,
                size: dir_size(&path),
                last_played: level.metadata().and_then(|m| m.modified()).ok().map(Into::into),
                backups: self.backups(&name),
                name: name.clone(),
            };
            worlds.insert(name, world);
        }
        for (name, _) in subdirs(&self.backups) {
            if worlds.contains_key(&name) {
                continue;
            }
            let backups = self.backups(&name);
            if !backups.is_empty() {
                let world = World {
                    name: name.clone(),
                    exists: false,
                    size: 0,
                    last_played: None,
                    backups,
                };
                worlds.insert(name, world);
            }
        }
        let mut worlds: Vec<World> = worlds.into_values().collect();
        worlds.sort_by_key(|w| std::cmp::Reverse(w.last_played));
        worlds
    }

    fn backups(&self, world: &str) -> Vec<Backup> {
        let Ok(rd) = std::fs::read_dir(self.backups.join(world)) else {
            return Vec::new();
        };
        let mut list: Vec<Backup> = rd
            .flatten()
            .filter_map(|e| {
                let file_name = e.file_name().into_string().ok()?;
                let stem = file_name.strip_suffix(".zip")?;
                let meta = e.metadata().ok().filter(|m| m.is_file())?;
                let created = stem
                    .get(..TIME_LEN)
                    .and_then(|t| NaiveDateTime::parse_from_str(t, TIME_FORMAT).ok())
                    .map(|t| t.and_utc())
                    .or_else(|| meta.modified().ok().map(Into::into))?;
                Some(Backup {
                    created,
                    size: meta.len(),
                    safety: stem.contains(SAFETY_SUFFIX),
                    file_name,
                })
            })
            .collect();
        list.sort_by(|a, b| {
            b.created
                .cmp(&a.created)
                .then_with(|| b.file_name.cmp(&a.file_name))
        });
        list
    }

    pub fn back_up(&self, world: &str) -> Result<Backup> {
        self.write_backup(world, false)
    }

    /// Back up every world and return how many there were. Stops at the first
    /// world that cannot be backed up.
    pub fn back_up_all(&self) -> Result<usize> {
        let mut n = 0;
        for world in self.list().iter().filter(|w| w.exists) {
            self.back_up(&world.name)?;
            n += 1;
        }
        Ok(n)
    }

    fn write_backup(&self, world: &str, safety: bool) -> Result<Backup> {
        let src = self.saves.join(checked(world)?);
        if !src.is_dir() {
            return Err(Error::World(format!("`{world}` was not found")));
        }
        let dir = self.backups.join(world);
        std::fs::create_dir_all(&dir).map_err(Error::io_at(&dir))?;

        let suffix = if safety { SAFETY_SUFFIX } else { "" };
        let base = format!("{}{suffix}", Utc::now().format(TIME_FORMAT));
        let mut file_name = format!("{base}.zip");
        let mut n = 2;
        while dir.join(&file_name).exists() {
            file_name = format!("{base}-{n}.zip");
            n += 1;
        }

        // Only a finished backup gets the `.zip` name.
        let tmp = dir.join(format!("{file_name}.part"));
        let out = dir.join(&file_name);
        let written = write_zip(&src, world, &tmp)
            .and_then(|()| std::fs::rename(&tmp, &out).map_err(Error::io_at(&out)));
        if let Err(e) = written {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        self.backups(world)
            .into_iter()
            .find(|b| b.file_name == file_name)
            .ok_or_else(|| Error::World("the backup could not be read back".into()))
    }

    /// Replace a world with a backup. The current world, if there is one, is
    /// backed up first, and it is only touched once the backup has been
    /// unpacked completely.
    pub fn restore(&self, world: &str, file_name: &str) -> Result<()> {
        let target = self.saves.join(checked(world)?);
        let backup = self.backups.join(world).join(checked(file_name)?);
        if target.is_symlink() {
            return Err(Error::World(format!(
                "`{world}` is a link to another folder; unpack the backup by hand"
            )));
        }

        // Leftovers of an interrupted restore; that world was backed up too.
        remove_dir(&self.staging)?;
        let result = self.unpack_and_swap(world, &backup, &target);
        let _ = remove_dir(&self.staging);
        result
    }

    fn unpack_and_swap(&self, world: &str, backup: &Path, target: &Path) -> Result<()> {
        let fresh = self.staging.join("new");
        let old = self.staging.join("old");
        extract_zip(backup, &fresh)?;
        if !fresh.join(LEVEL_FILE).is_file() {
            return Err(Error::World("the backup does not contain a world".into()));
        }
        std::fs::create_dir_all(&self.saves).map_err(Error::io_at(&self.saves))?;
        let replaces = target.exists();
        if replaces {
            self.write_backup(world, true)?;
            std::fs::rename(target, &old).map_err(Error::io_at(target))?;
        }
        if let Err(e) = std::fs::rename(&fresh, target) {
            if replaces {
                std::fs::rename(&old, target).map_err(Error::io_at(target))?;
            }
            return Err(Error::io_at(target)(e));
        }
        Ok(())
    }

    pub fn delete_backup(&self, world: &str, file_name: &str) -> Result<()> {
        let dir = self.backups.join(checked(world)?);
        let path = dir.join(checked(file_name)?);
        std::fs::remove_file(&path).map_err(Error::io_at(&path))?;
        // Only succeeds when this was the last backup.
        let _ = std::fs::remove_dir(&dir);
        Ok(())
    }
}

/// Accept only a plain file or folder name, never a path.
fn checked(name: &str) -> Result<&str> {
    let mut parts = Path::new(name).components();
    match (parts.next(), parts.next()) {
        (Some(Component::Normal(p)), None) if p == name => Ok(name),
        _ => Err(Error::World(format!("invalid name `{name}`"))),
    }
}

fn subdirs(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    rd.flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| Some((e.file_name().into_string().ok()?, e.path())))
        .collect()
}

fn dir_size(dir: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    rd.flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => dir_size(&e.path()),
            Ok(m) if m.is_file() => m.len(),
            _ => 0,
        })
        .sum()
}

fn remove_dir(dir: &Path) -> Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::io_at(dir)(e)),
        _ => Ok(()),
    }
}

fn write_zip(src: &Path, root: &str, out: &Path) -> Result<()> {
    let file = std::fs::File::create(out).map_err(Error::io_at(out))?;
    let mut zip = zip::ZipWriter::new(BufWriter::new(file));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut stack = vec![(src.to_owned(), root.to_owned())];
    while let Some((dir, prefix)) = stack.pop() {
        zip.add_directory(prefix.as_str(), opts)?;
        for entry in std::fs::read_dir(&dir).map_err(Error::io_at(&dir))? {
            let entry = entry.map_err(Error::io_at(&dir))?;
            let path = entry.path();
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| Error::World(format!("unsupported file name: {}", path.display())))?;
            let ty = entry.file_type().map_err(Error::io_at(&path))?;
            let rel = format!("{prefix}/{name}");
            if ty.is_dir() {
                stack.push((path, rel));
            } else if ty.is_file() {
                if name == LOCK_FILE {
                    continue;
                }
                let file = std::fs::File::open(&path).map_err(Error::io_at(&path))?;
                let size = file.metadata().map_err(Error::io_at(&path))?.len();
                zip.start_file(rel, opts.large_file(size >= u32::MAX as u64))?;
                std::io::copy(&mut BufReader::new(file), &mut zip).map_err(Error::io_at(&path))?;
            } else {
                // Better no backup than one that silently misses files.
                return Err(Error::World(format!("{rel} is a link and cannot be backed up")));
            }
        }
    }
    let mut buf = zip.finish()?;
    buf.flush().map_err(Error::io_at(out))?;
    buf.get_ref().sync_all().map_err(Error::io_at(out))
}

/// Unpack a backup into `dest`, dropping the world folder at the top.
fn extract_zip(backup: &Path, dest: &Path) -> Result<()> {
    let file = std::fs::File::open(backup).map_err(Error::io_at(backup))?;
    let mut zip = zip::ZipArchive::new(BufReader::new(file))?;
    std::fs::create_dir_all(dest).map_err(Error::io_at(dest))?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let Some(path) = entry.enclosed_name() else {
            return Err(Error::World("the backup contains an unsafe path".into()));
        };
        let rel: PathBuf = path.components().skip(1).collect();
        let target = dest.join(&rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&target).map_err(Error::io_at(&target))?;
            continue;
        }
        if rel.as_os_str().is_empty() {
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(Error::io_at(parent))?;
        }
        let mut out = std::fs::File::create(&target).map_err(Error::io_at(&target))?;
        // Also verifies the checksum of the entry.
        std::io::copy(&mut entry, &mut out).map_err(Error::io_at(&target))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        _tmp: tempfile::TempDir,
        root: PathBuf,
        worlds: Worlds,
    }

    fn fixture() -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_owned();
        let inst = root.join("instances/survival");
        let worlds = Worlds::new(&inst, &inst.join("minecraft"), &root.join("backups/survival"));
        Fixture {
            _tmp: tmp,
            root,
            worlds,
        }
    }

    fn write_world(f: &Fixture, name: &str, level: &str) -> PathBuf {
        let dir = f.worlds.saves.join(name);
        std::fs::create_dir_all(dir.join("region")).unwrap();
        std::fs::create_dir_all(dir.join("datapacks")).unwrap();
        std::fs::write(dir.join(LEVEL_FILE), level).unwrap();
        std::fs::write(dir.join("region/r.0.0.mca"), "chunks").unwrap();
        std::fs::write(dir.join(LOCK_FILE), "x").unwrap();
        dir
    }

    fn level(dir: &Path) -> String {
        std::fs::read_to_string(dir.join(LEVEL_FILE)).unwrap()
    }

    #[test]
    fn backs_up_and_restores() {
        let f = fixture();
        let dir = write_world(&f, "New World ä", "one");
        let first = f.worlds.back_up("New World ä").unwrap();
        assert!(!first.safety);

        std::fs::write(dir.join(LEVEL_FILE), "two").unwrap();
        std::fs::write(dir.join("extra.txt"), "x").unwrap();
        f.worlds.restore("New World ä", &first.file_name).unwrap();
        assert_eq!(level(&dir), "one");
        assert_eq!(
            std::fs::read_to_string(dir.join("region/r.0.0.mca")).unwrap(),
            "chunks"
        );
        assert!(dir.join("datapacks").is_dir());
        assert!(!dir.join("extra.txt").exists());
        assert!(!dir.join(LOCK_FILE).exists());
        assert!(!f.worlds.staging.exists());

        // The replaced world was kept and can be brought back.
        let list = f.worlds.list();
        assert_eq!(list[0].backups.len(), 2);
        let safety = list[0].backups.iter().find(|b| b.safety).unwrap();
        f.worlds.restore("New World ä", &safety.file_name).unwrap();
        assert_eq!(level(&dir), "two");
    }

    #[test]
    fn same_second_backups_do_not_overwrite() {
        let f = fixture();
        write_world(&f, "w", "one");
        for _ in 0..3 {
            f.worlds.back_up("w").unwrap();
        }
        assert_eq!(f.worlds.list()[0].backups.len(), 3);
    }

    #[test]
    fn backs_up_every_existing_world() {
        let f = fixture();
        assert_eq!(f.worlds.back_up_all().unwrap(), 0);
        write_world(&f, "a", "one");
        write_world(&f, "b", "one");
        let gone = write_world(&f, "gone", "one");
        f.worlds.back_up("gone").unwrap();
        std::fs::remove_dir_all(gone).unwrap();

        assert_eq!(f.worlds.back_up_all().unwrap(), 2);
        assert!(f.worlds.list().iter().all(|w| w.backups.len() == 1));
    }

    #[test]
    fn deleted_worlds_are_listed_and_restorable() {
        let f = fixture();
        write_world(&f, "w", "one");
        let b = f.worlds.back_up("w").unwrap();
        // Deleting the whole instance leaves the backups alone.
        std::fs::remove_dir_all(f.root.join("instances")).unwrap();
        let list = f.worlds.list();
        assert_eq!(list.len(), 1);
        assert!(!list[0].exists);
        f.worlds.restore("w", &b.file_name).unwrap();
        assert!(f.worlds.list()[0].exists);

        f.worlds.delete_backup("w", &b.file_name).unwrap();
        assert!(f.worlds.list()[0].backups.is_empty());
        assert!(!f.worlds.backups.join("w").exists());
    }

    #[test]
    fn broken_backup_leaves_the_world_alone() {
        let f = fixture();
        let dir = write_world(&f, "w", "one");
        let b = f.worlds.back_up("w").unwrap();
        let path = f.worlds.backups.join("w").join(&b.file_name);

        let bytes = std::fs::read(&path).unwrap();
        std::fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
        assert!(f.worlds.restore("w", &b.file_name).is_err());

        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        zip.start_file("w/readme.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.finish().unwrap();
        assert!(f.worlds.restore("w", &b.file_name).is_err());

        assert_eq!(level(&dir), "one");
        assert!(dir.join(LOCK_FILE).exists());
        assert!(!f.worlds.staging.exists());
    }

    #[test]
    fn rejects_paths() {
        let f = fixture();
        write_world(&f, "w", "one");
        for bad in ["", ".", "..", "../w", "a/b", "/etc", "w/"] {
            assert!(f.worlds.back_up(bad).is_err(), "{bad}");
            assert!(f.worlds.restore(bad, "x.zip").is_err(), "{bad}");
            assert!(f.worlds.restore("w", bad).is_err(), "{bad}");
            assert!(f.worlds.delete_backup("w", bad).is_err(), "{bad}");
        }
        assert!(f.worlds.back_up("missing").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn links_fail_instead_of_being_skipped() {
        let f = fixture();
        let dir = write_world(&f, "w", "one");
        std::os::unix::fs::symlink("/etc/hostname", dir.join("link")).unwrap();
        assert!(f.worlds.back_up("w").is_err());
        assert!(f.worlds.back_up_all().is_err());
        assert_eq!(std::fs::read_dir(f.worlds.backups.join("w")).unwrap().count(), 0);
    }
}
