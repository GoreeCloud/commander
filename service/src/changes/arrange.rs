//! Creating folders, and moving and removing files and folders.
//!
//! Nothing here overwrites or erases anything. A move only lands on a free
//! name. A removed item goes to the private folder with the undo copies, and
//! undoing the removal brings the same item back. Before that, everything in
//! it is listed, and the list is compared once more after the item has moved.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use rustix::fs::{
    fstat, fsync, mkdirat, openat, renameat_with, statat, unlinkat, AtFlags, Dir, FileType, Mode,
    OFlags, RenameFlags, Stat,
};
use rustix::io::Errno;
use serde::Deserialize;
use serde_json::Value;

use super::{
    args, conflict, digest, explain, rename_fault, unavailable, Changes, Diff, Draft, Facts, Kind,
    Moment, Place, Ready, Record, DIFF_BYTES, DIFF_LINES, MAX_SAVED_BYTES, NEEDS, STARTUP_NAMES,
};
use crate::access::Scope;
use crate::clock;
use crate::fault::{Fault, Outcome};
use crate::policy::{Capability, Policy};

pub const NAMES: [&str; 3] = ["create_folder", "move_item", "remove_item"];
pub(super) const REMOVE: &[Capability] = &[Capability::Remove, Capability::Write, Capability::Read];

const MAX_ENTRIES: usize = 20_000;
const MAX_LISTING: usize = 4 * 1024 * 1024;
const MAX_DEPTH: usize = 64;
/// The name of a removed item inside the folder of its change.
const HELD: &str = "removed";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FolderArgs {
    grant: String,
    path: String,
    #[serde(default)]
    preview: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MoveArgs {
    grant: String,
    path: String,
    to: String,
    #[serde(default)]
    preview: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveArgs {
    grant: String,
    path: String,
    sha256: Option<String>,
    #[serde(default)]
    preview: bool,
}

fn missing() -> Fault {
    Fault::new("not_found", "Nothing exists at that path.")
}

fn taken() -> Fault {
    Fault::new(
        "already_exists",
        "Something is already at that path. Nothing is ever overwritten.",
    )
}

fn move_fault(error: Errno) -> Fault {
    match error {
        Errno::EXIST | Errno::NOTEMPTY => taken(),
        Errno::NOENT => conflict(),
        Errno::XDEV => Fault::unavailable(
            "Those two places are on different disks, so this cannot be done in one step.",
        ),
        Errno::BUSY => {
            Fault::unavailable("That folder is in use by the system, so it stays where it is.")
        }
        other => rename_fault(other),
    }
}

/// Says whether two looks at a name found the same file or folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Thing {
    folder: bool,
    disk: u64,
    number: u64,
    mode: u32,
}

impl Thing {
    fn same(self, other: Self) -> bool {
        (self.folder, self.disk, self.number) == (other.folder, other.disk, other.number)
    }
}

impl Place {
    fn look(&self) -> Outcome<Option<Stat>> {
        match statat(&self.folder, self.name.as_str(), AtFlags::SYMLINK_NOFOLLOW) {
            Ok(stat) => Ok(Some(stat)),
            Err(Errno::NOENT) => Ok(None),
            Err(error) => Err(Fault::from_errno(error)),
        }
    }

    /// What is under this name, if it may be moved at all.
    fn thing(&self) -> Outcome<Option<Thing>> {
        let Some(stat) = self.look()? else {
            return Ok(None);
        };
        let folder = match FileType::from_raw_mode(stat.st_mode) {
            FileType::RegularFile => false,
            FileType::Directory => true,
            _ => {
                return Err(Fault::denied(
                    "Only ordinary files and folders can be moved or removed.",
                ))
            }
        };
        if stat.st_uid != rustix::process::geteuid().as_raw() {
            return Err(Fault::denied("That belongs to another account."));
        }
        Ok(Some(Thing {
            folder,
            disk: stat.st_dev,
            number: stat.st_ino,
            mode: stat.st_mode & 0o777,
        }))
    }

    /// The text of a file, or the list of everything in a folder. Its digest
    /// names this exact version.
    fn contents(&self, scope: &Scope, folder: bool) -> Outcome<Vec<u8>> {
        if folder {
            return Survey::of(self, scope).map(String::into_bytes);
        }
        self.current()?.ok_or_else(missing)
    }

    fn shift(&self, to: &Self) -> Result<(), Errno> {
        renameat_with(
            &self.folder,
            self.name.as_str(),
            &to.folder,
            to.name.as_str(),
            RenameFlags::NOREPLACE,
        )?;
        let _ = fsync(&self.folder);
        let _ = fsync(&to.folder);
        Ok(())
    }

    pub(super) fn make_folder(&self) -> Outcome<()> {
        mkdirat(&self.folder, self.name.as_str(), Mode::from_raw_mode(0o777)).map_err(|error| {
            match error {
                Errno::EXIST => taken(),
                other => Fault::from_errno(other),
            }
        })?;
        let _ = fsync(&self.folder);
        Ok(())
    }

    /// The kernel only does this to an empty folder.
    pub(super) fn drop_folder(&self) -> Outcome<()> {
        unlinkat(&self.folder, self.name.as_str(), AtFlags::REMOVEDIR).map_err(
            |error| match error {
                Errno::NOTEMPTY | Errno::EXIST | Errno::NOTDIR | Errno::NOENT => Fault::new(
                    "changed_meanwhile",
                    "That folder is gone or is no longer empty.",
                ),
                other => Fault::from_errno(other),
            },
        )?;
        let _ = fsync(&self.folder);
        Ok(())
    }

    /// Move the file or folder here to a free name.
    pub(super) fn move_to(
        &self,
        to: &Self,
        scope: &Scope,
        folder: bool,
        at: &mut dyn FnMut(Moment),
    ) -> Outcome<()> {
        let before = self
            .thing()?
            .filter(|thing| thing.folder == folder)
            .ok_or_else(conflict)?;
        if folder {
            Survey::of(self, scope)?;
        }
        at(Moment::BeforeSwap);
        self.shift(to).map_err(move_fault)?;
        if to
            .thing()
            .is_ok_and(|now| now.is_some_and(|now| now.same(before)))
        {
            return Ok(());
        }
        // Another program put something else here first. Give it back.
        to.shift(self).map_err(move_fault)?;
        Err(conflict())
    }

    /// Move what is here into `hold`, if it is still the expected version.
    pub(super) fn take_to(
        &self,
        hold: &Self,
        scope: &Scope,
        folder: bool,
        expected: &str,
        at: &mut dyn FnMut(Moment),
    ) -> Outcome<()> {
        self.thing()?
            .filter(|thing| thing.folder == folder)
            .ok_or_else(conflict)?;
        if digest(&self.contents(scope, folder)?) != expected {
            return Err(conflict());
        }
        at(Moment::BeforeSwap);
        match self.shift(hold) {
            Ok(()) => {}
            // Undo copies on another disk. The copy made earlier is used.
            Err(Errno::XDEV) if !folder => return self.put(Some(expected), None),
            Err(Errno::XDEV) => {
                return Err(Fault::unavailable(
                    "The undo copies are on another disk, so a whole folder cannot be removed safely. Remove its files first.",
                ));
            }
            Err(error) => return Err(move_fault(error)),
        }
        let kept = hold
            .thing()
            .is_ok_and(|now| now.is_some_and(|now| now.folder == folder))
            && hold
                .contents(scope, folder)
                .is_ok_and(|now| digest(&now) == expected);
        if kept {
            return Ok(());
        }
        at(Moment::BeforeSwapBack);
        hold.shift(self).map_err(|_| {
            Fault::new(
                "changed_meanwhile",
                "It changed at the last moment and its name was taken again. It is kept with the undo copies. Free the name, then undo this change.",
            )
        })?;
        Err(conflict())
    }
}

/// Lists everything in a folder, and refuses what must stay in place.
struct Survey<'a> {
    scope: &'a Scope,
    disk: u64,
    count: usize,
    text: String,
}

impl<'a> Survey<'a> {
    fn of(place: &Place, scope: &'a Scope) -> Outcome<String> {
        let folder = open_folder(&place.folder, OsStr::new(&place.name))?;
        let disk = fstat(&folder).map_err(Fault::from_errno)?.st_dev;
        let mut survey = Self {
            scope,
            disk,
            count: 0,
            text: String::new(),
        };
        survey.walk(&folder, Path::new(""), 0)?;
        Ok(survey.text)
    }

    fn walk(&mut self, folder: &OwnedFd, path: &Path, depth: usize) -> Outcome<()> {
        let limit = || {
            Fault::new(
                "too_large",
                "That folder holds too much to move or remove at once.",
            )
        };
        if depth > MAX_DEPTH {
            return Err(limit());
        }
        let mut names: Vec<OsString> = Vec::new();
        for entry in Dir::read_from(folder).map_err(Fault::from_errno)? {
            let entry = entry.map_err(Fault::from_errno)?;
            let name = OsStr::from_bytes(entry.file_name().to_bytes());
            if name != "." && name != ".." {
                names.push(name.to_owned());
            }
            if self.count.saturating_add(names.len()) > MAX_ENTRIES {
                return Err(limit());
            }
        }
        names.sort();
        for name in names {
            self.count += 1;
            let shown = name.to_string_lossy();
            if self.scope.hides(&shown) || STARTUP_NAMES.contains(&shown.to_lowercase().as_str()) {
                return Err(Fault::denied(
                    "That folder holds protected files or files that start programs, so it stays where it is.",
                ));
            }
            let stat = statat(folder, name.as_os_str(), AtFlags::SYMLINK_NOFOLLOW)
                .map_err(|_| conflict())?;
            if stat.st_uid != rustix::process::geteuid().as_raw() {
                return Err(Fault::denied(
                    "Something in that folder belongs to another account.",
                ));
            }
            if stat.st_dev != self.disk {
                return Err(Fault::denied(
                    "Another disk is attached inside that folder, so it stays where it is.",
                ));
            }
            let path = path.join(&name);
            let changed = format!(
                "changed {} +{} ns",
                clock::format_utc(stat.st_mtime),
                stat.st_mtime_nsec
            );
            // Quoted, so that no file name can pretend to be another line.
            self.text
                .push_str(&match FileType::from_raw_mode(stat.st_mode) {
                    FileType::RegularFile => {
                        format!("{path:?}: file, {} bytes, {changed}\n", stat.st_size)
                    }
                    FileType::Symlink => format!("{path:?}: link, {changed}\n"),
                    FileType::Directory => format!("{path:?}: folder\n"),
                    _ => {
                        return Err(Fault::denied(
                            "That folder holds a socket, pipe or device, so it stays where it is.",
                        ))
                    }
                });
            if self.text.len() > MAX_LISTING {
                return Err(limit());
            }
            if FileType::from_raw_mode(stat.st_mode) == FileType::Directory {
                self.walk(&open_folder(folder, &name)?, &path, depth + 1)?;
            }
        }
        Ok(())
    }
}

fn facts(kind: Kind, folder: bool, to: Option<&str>, before: &[u8]) -> Diff {
    explain(
        Facts {
            kind,
            folder,
            to,
            executable: false,
        },
        before,
        b"",
        DIFF_LINES,
        DIFF_BYTES,
    )
}

fn open_folder(parent: &OwnedFd, name: &OsStr) -> Outcome<OwnedFd> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    openat(parent, name, flags, Mode::empty()).map_err(Fault::from_errno)
}

impl Changes {
    pub fn prepare_folder(
        &self,
        policy: &Policy,
        arguments: &Value,
        client: &str,
        now: i64,
    ) -> Outcome<Ready> {
        let a: FolderArgs = args(arguments)?;
        let grant = policy.grant(&a.grant, NEEDS, now)?;
        let place = self.place(policy, grant, &a.path)?;
        if place.look()?.is_some() {
            return Err(taken());
        }
        let diff = facts(Kind::CreateFolder, true, None, b"");
        self.enter(
            grant,
            Draft::new(Kind::CreateFolder, place.path, diff),
            a.preview,
            client,
        )
    }

    pub fn prepare_move(
        &self,
        policy: &Policy,
        arguments: &Value,
        client: &str,
        now: i64,
    ) -> Outcome<Ready> {
        let a: MoveArgs = args(arguments)?;
        let grant = policy.grant(&a.grant, NEEDS, now)?;
        let from = self.place(policy, grant, &a.path)?;
        let folder = from.thing()?.ok_or_else(missing)?.folder;
        let to = self.place(policy, grant, &a.to)?;
        if Path::new(&to.path).starts_with(&from.path) {
            return Err(Fault::invalid(
                "Give a new path that is not the old one or inside it.",
            ));
        }
        if to.look()?.is_some() {
            return Err(taken());
        }
        if folder {
            Survey::of(&from, &Scope::open(grant, &policy.deny_names)?)?;
        }
        let diff = facts(Kind::Move, folder, Some(&to.path), b"");
        let draft = Draft {
            to: Some(to.path),
            folder,
            ..Draft::new(Kind::Move, from.path, diff)
        };
        self.enter(grant, draft, a.preview, client)
    }

    pub fn prepare_remove(
        &self,
        policy: &Policy,
        arguments: &Value,
        client: &str,
        now: i64,
    ) -> Outcome<Ready> {
        let a: RemoveArgs = args(arguments)?;
        let grant = policy.grant(&a.grant, REMOVE, now)?;
        let mut place = self.place(policy, grant, &a.path)?;
        place.limit = MAX_SAVED_BYTES;
        let thing = place.thing()?.ok_or_else(missing)?;
        let before = place.contents(&Scope::open(grant, &policy.deny_names)?, thing.folder)?;
        match a.sha256.as_deref() {
            Some(sha256) if sha256 != digest(&before) => return Err(conflict()),
            None if !a.preview => {
                return Err(Fault::invalid(
                    "Send the sha256 of what you want to remove. A preview shows it, together with what would go.",
                ));
            }
            _ => {}
        }
        let diff = facts(Kind::Remove, thing.folder, None, &before);
        let draft = Draft {
            folder: thing.folder,
            mode: Some(thing.mode),
            before: Some(before),
            ..Draft::new(Kind::Remove, place.path, diff)
        };
        self.enter(grant, draft, a.preview, client)
    }

    /// Where a removed item is kept.
    fn hold(&self, record: &Record) -> Outcome<Place> {
        let folder = File::open(self.folder()?.join(record.name()))
            .map_err(|_| unavailable("the folder for this change is missing."))?;
        Ok(Place {
            folder: folder.into(),
            name: HELD.into(),
            path: HELD.into(),
            limit: MAX_SAVED_BYTES,
            executable: false,
            mode: None,
        })
    }

    pub(super) fn holds(&self, record: &Record) -> bool {
        self.hold(record)
            .is_ok_and(|hold| hold.look().is_ok_and(|found| found.is_some()))
    }

    pub(super) fn arrange(&self, policy: &Policy, record: &Record, now: i64) -> Outcome<()> {
        let place = self.target(policy, record, &record.path, now)?;
        let needs = if record.kind == Kind::Remove {
            REMOVE
        } else {
            NEEDS
        };
        let grant = policy.grant(&record.grant, needs, now)?;
        let scope = Scope::open(grant, &policy.deny_names)?;
        match (record.kind, &record.to, &record.before_sha256) {
            (Kind::CreateFolder, _, _) => place.make_folder(),
            (Kind::Move, Some(to), _) => place.move_to(
                &self.target(policy, record, to, now)?,
                &scope,
                record.folder,
                &mut |_| {},
            ),
            (Kind::Remove, _, Some(expected)) => place.take_to(
                &self.hold(record)?,
                &scope,
                record.folder,
                expected,
                &mut |_| {},
            ),
            _ => Err(unavailable("the change record is not complete.")),
        }
    }

    pub(super) fn arrange_back(&self, policy: &Policy, record: &Record, now: i64) -> Outcome<()> {
        let mut place = self.target(policy, record, &record.path, now)?;
        let grant = policy.grant(&record.grant, NEEDS, now)?;
        let scope = Scope::open(grant, &policy.deny_names)?;
        match (record.kind, &record.to, &record.before_sha256) {
            (Kind::CreateFolder, _, _) => place.drop_folder(),
            (Kind::Move, Some(to), _) => self.target(policy, record, to, now)?.move_to(
                &place,
                &scope,
                record.folder,
                &mut |_| {},
            ),
            (Kind::Remove, _, Some(expected)) => {
                if self.holds(record) {
                    return self.hold(record)?.shift(&place).map_err(move_fault);
                }
                if record.folder {
                    return Err(unavailable(
                        "the removed folder is not with the undo copies.",
                    ));
                }
                let before = self.blob(record.id, "before", expected)?;
                place.mode = record.mode;
                place.put(None, Some(&before))
            }
            _ => Err(unavailable("the change record is not complete.")),
        }
    }
}

/// The first lines of a long list, and whether something was left out.
pub(super) fn listing(text: &str, max_lines: usize, max_bytes: usize) -> (String, bool) {
    let mut shown = String::new();
    for (count, line) in text.split_inclusive('\n').enumerate() {
        if count >= max_lines || shown.len().saturating_add(line.len()) > max_bytes {
            return (shown, true);
        }
        shown.push_str(line);
    }
    (shown, false)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    //! Another program steps in at the worst possible moment.

    use super::*;
    use std::fs;
    use std::path::PathBuf;

    struct Folder(PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    impl Folder {
        fn new(name: &str) -> Self {
            let base = std::env::temp_dir().join(format!("gca-{}-{name}", std::process::id()));
            fs::create_dir_all(base.join("grant/box")).unwrap();
            fs::create_dir(base.join("hold")).unwrap();
            fs::write(base.join("grant/file"), "old").unwrap();
            fs::write(base.join("grant/box/inside"), "old").unwrap();
            Self(base)
        }

        fn place(&self, folder: &str, name: &str) -> Place {
            Place {
                folder: File::open(self.0.join(folder)).unwrap().into(),
                name: name.into(),
                path: name.into(),
                limit: MAX_SAVED_BYTES,
                executable: false,
                mode: None,
            }
        }

        fn scope(&self) -> Scope {
            Scope::at(&self.0.join("grant"), &[]).unwrap()
        }

        fn text(&self, name: &str) -> String {
            fs::read_to_string(self.0.join(name)).unwrap()
        }

        fn replace(&self, name: &str) {
            fs::write(self.0.join("theirs"), "theirs").unwrap();
            fs::rename(self.0.join("theirs"), self.0.join(name)).unwrap();
        }
    }

    #[test]
    fn a_move_gives_back_what_appeared_at_the_last_moment() {
        let base = Folder::new("move");
        let (from, to) = (base.place("grant", "file"), base.place("grant", "new"));
        let done = from.move_to(&to, &base.scope(), false, &mut |_| {
            base.replace("grant/file")
        });
        assert_eq!(done.unwrap_err().code, "changed_meanwhile");
        assert_eq!(base.text("grant/file"), "theirs");
        assert!(!base.0.join("grant/new").exists());
    }

    #[test]
    fn a_move_never_lands_on_something_new() {
        let base = Folder::new("land");
        let (from, to) = (base.place("grant", "file"), base.place("grant", "new"));
        let done = from.move_to(&to, &base.scope(), false, &mut |_| {
            base.replace("grant/new")
        });
        assert_eq!(done.unwrap_err().code, "already_exists");
        assert_eq!(
            (base.text("grant/file"), base.text("grant/new")),
            ("old".into(), "theirs".into())
        );
    }

    #[test]
    fn a_removal_gives_back_what_changed_at_the_last_moment() {
        let base = Folder::new("remove");
        for (name, folder, changed) in [
            ("file", false, "grant/file"),
            ("box", true, "grant/box/late"),
        ] {
            let place = base.place("grant", name);
            let expected = digest(&place.contents(&base.scope(), folder).unwrap());
            let done = place.take_to(
                &base.place("hold", HELD),
                &base.scope(),
                folder,
                &expected,
                &mut |moment| {
                    if moment == Moment::BeforeSwap {
                        base.replace(changed);
                    }
                },
            );
            assert_eq!(done.unwrap_err().code, "changed_meanwhile");
            assert_eq!(base.text(changed), "theirs");
            assert!(!base.0.join("hold/removed").exists());
        }
    }

    #[test]
    fn a_removal_that_cannot_be_given_back_is_kept() {
        let base = Folder::new("kept");
        let place = base.place("grant", "file");
        let done = place.take_to(
            &base.place("hold", HELD),
            &base.scope(),
            false,
            &digest(b"old"),
            &mut |moment| match moment {
                Moment::BeforeSwap => base.replace("grant/file"),
                Moment::BeforeSwapBack => fs::write(base.0.join("grant/file"), "newest").unwrap(),
            },
        );
        assert!(done
            .unwrap_err()
            .message
            .contains("kept with the undo copies"));
        assert_eq!(
            (base.text("grant/file"), base.text("hold/removed")),
            ("newest".into(), "theirs".into())
        );
    }
}
