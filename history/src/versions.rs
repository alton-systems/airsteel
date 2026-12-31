// SPDX-License-Identifier: GPL-3.0-or-later
//! Versions: commits in a bare Git repository, `history.git`, with one file,
//! the song. All through gix. It is opened isolated: no setting of the
//! person's own Git is read, and so neither is their name or email.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gix::bstr::{BStr, BString, ByteSlice};
use gix::objs::tree::{Entry, EntryKind};
use gix::{ObjectId, Repository};
use gix_pack::data::output;

use crate::log::sync;
use crate::undo::Who;

const BRANCH: &str = "refs/heads/main";
const SESSION: &str = "Airsteel-Session: ";
const WHY: &str = "Airsteel-Why: ";
/// Each object is a file of its own, of 4 KB at least, until there are this
/// many: then they go into one pack. A version is three.
const LOOSE_MAX: usize = 1000;

/// A text worth coming back to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub id: String,
    /// To the second.
    pub when: SystemTime,
    pub who: Who,
    /// The versions made between opening a song and closing it have the same.
    pub session: String,
}

/// A version to be made.
pub(crate) struct New {
    pub text: String,
    pub who: Who,
    pub session: String,
    pub when: SystemTime,
}

pub(crate) struct Versions {
    repo: Repository,
    /// The song's file name.
    name: BString,
    loose: usize,
}

/// The id Git gives a text, without writing it.
pub(crate) fn id_of(text: &str) -> String {
    gix::objs::compute_hash(
        gix::hash::Kind::Sha1,
        gix::objs::Kind::Blob,
        text.as_bytes(),
    )
    .expect("SHA-1 is built in, and a score is no attack on it")
    .to_string()
}

impl Versions {
    /// Opens the repository to write in it, or makes it. Only for who holds the
    /// song's lock: what a killed process left behind is cleared.
    pub fn open(path: &Path, name: BString) -> io::Result<Versions> {
        if !path.exists() {
            // Made aside, so that there is never half a repository.
            let new = path.with_extension("new");
            if new.exists() {
                fs::remove_dir_all(&new)?;
            }
            gix::ThreadSafeRepository::init_opts(
                &new,
                gix::create::Kind::Bare,
                gix::create::Options::default(),
                gix::open::Options::isolated(),
            )
            .map_err(io::Error::other)?;
            fs::rename(&new, path)?;
        }
        let lock = path.join(BRANCH).with_extension("lock");
        if lock.exists() {
            fs::remove_file(lock)?;
        }
        let repo = open(path)?;
        let loose = loose(&repo)?.len();
        Ok(Versions { repo, name, loose })
    }

    /// Makes a version, unless the text is the last version's.
    pub fn save(&mut self, new: &New) -> io::Result<()> {
        let parent = last(&self.repo)?;
        let repo = &self.repo;
        let blob = repo
            .write_blob(&new.text)
            .map_err(io::Error::other)?
            .detach();
        let entry = Entry {
            mode: EntryKind::Blob.into(),
            filename: self.name.clone(),
            oid: blob,
        };
        let tree = gix::objs::Tree {
            entries: vec![entry],
        };
        let tree = repo.write_object(tree).map_err(io::Error::other)?.detach();
        if let Some(parent) = parent {
            let parent = repo.find_commit(parent).map_err(io::Error::other)?;
            if parent.tree_id().map_err(io::Error::other)? == tree {
                return Ok(());
            }
        }

        let (title, name, email, why) = match new.who {
            Who::Person => ("Save", "Person", "person@airsteel.invalid", "save"),
            Who::Outside => (
                "Changed outside",
                "Outside",
                "outside@airsteel.invalid",
                "outside",
            ),
        };
        let seconds = new.when.duration_since(UNIX_EPOCH).unwrap_or_default();
        let time = format!("{} +0000", seconds.as_secs());
        let who = gix::actor::SignatureRef {
            name: name.into(),
            email: email.into(),
            time: &time,
        };
        let message = format!("{title}\n\n{SESSION}{}\n{WHY}{why}\n", new.session);
        let commit = repo
            .new_commit_as(who, who, message, tree, parent)
            .map_err(io::Error::other)?
            .id;

        // The branch only moves to what is on the disk already: gix leaves
        // that to us.
        for id in [blob, tree, commit] {
            let object = object_path(repo, id);
            if object.exists() {
                sync(&object)?;
                sync(object.parent().expect("an object is in a folder"))?;
            }
        }
        sync(&repo.path().join("objects"))?;
        repo.reference(
            BRANCH,
            commit,
            gix::refs::transaction::PreviousValue::Any,
            "",
        )
        .map_err(io::Error::other)?;
        let branch = repo.path().join(BRANCH);
        sync(&branch)?;
        sync(branch.parent().expect("a branch is in a folder"))?;

        self.loose += 3;
        if self.loose > LOOSE_MAX {
            self.pack()?;
        }
        Ok(())
    }

    /// Puts the loose objects into a pack. Killed at any point, each object is
    /// still in one place at least. They go in whole: finding what they share
    /// would make it a third as big again, and `git gc` can do it.
    fn pack(&mut self) -> io::Result<()> {
        let ids = loose(&self.repo)?;
        let mut entries = Vec::with_capacity(ids.len());
        for &id in &ids {
            let object = self.repo.find_object(id).map_err(io::Error::other)?;
            let data = gix::objs::Data {
                kind: object.kind,
                object_hash: id.kind(),
                data: &object.data,
            };
            let count = output::Count::from_data(id, None);
            let entry = output::Entry::from_data(&count, &data, gix_zlib::Compression::DEFAULT);
            entries.push(entry.map_err(io::Error::other)?);
        }
        let mut pack = Vec::new();
        let parts = output::bytes::FromEntriesIter::new(
            std::iter::once(Ok(entries)),
            &mut pack,
            ids.len() as u32,
            gix_pack::data::Version::V2,
            gix::hash::Kind::Sha1,
        );
        for part in parts {
            part.map_err(io::Error::other)?;
        }
        // It reads the pack back as it makes the index, and checks it.
        let folder = self.repo.path().join("objects/pack");
        let written = gix_pack::Bundle::write_to_directory(
            &mut &pack[..],
            Some(&folder),
            &mut gix::progress::Discard,
            &AtomicBool::new(false),
            None::<gix::OdbHandle>,
            gix::hash::Kind::Sha1,
            gix_pack::bundle::write::Options {
                thread_limit: Some(1),
                ..Default::default()
            },
        )
        .map_err(io::Error::other)?;
        for path in [&written.data_path, &written.index_path]
            .into_iter()
            .flatten()
        {
            sync(path)?;
        }
        sync(&folder)?;
        if let Some(keep) = written.keep_path {
            fs::remove_file(keep)?;
        }
        for id in ids {
            fs::remove_file(object_path(&self.repo, id))?;
        }
        self.loose = 0;
        Ok(())
    }
}

fn open(path: &Path) -> io::Result<Repository> {
    gix::open_opts(path, gix::open::Options::isolated()).map_err(io::Error::other)
}

/// The newest version.
fn last(repo: &Repository) -> io::Result<Option<ObjectId>> {
    let branch = repo.try_find_reference(BRANCH).map_err(io::Error::other)?;
    Ok(branch.map(|branch| branch.id().detach()))
}

fn object_path(repo: &Repository, id: ObjectId) -> PathBuf {
    let hex = id.to_string();
    let folder = repo.path().join("objects").join(&hex[..2]);
    folder.join(&hex[2..])
}

/// The objects that are a file each.
fn loose(repo: &Repository) -> io::Result<Vec<ObjectId>> {
    let mut ids = Vec::new();
    for folder in fs::read_dir(repo.path().join("objects"))? {
        let folder = folder?;
        let Some(start) = folder.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if start.len() != 2 {
            continue;
        }
        for file in fs::read_dir(folder.path())? {
            let rest = file?.file_name();
            let hex = format!("{start}{}", rest.to_string_lossy());
            // What isn't an id is what a killed process was writing.
            ids.extend(ObjectId::from_hex(hex.as_bytes()));
        }
    }
    Ok(ids)
}

/// All the versions, the newest first. None if there is no repository.
pub(crate) fn list(path: &Path) -> io::Result<Vec<Version>> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let repo = open(path)?;
    let mut next = last(&repo)?;
    let mut versions = Vec::new();
    while let Some(id) = next {
        let commit = repo.find_commit(id).map_err(io::Error::other)?;
        let seconds = commit.time().map_err(io::Error::other)?.seconds;
        let message = commit.message_raw().map_err(io::Error::other)?;
        let trailer = |name: &str| {
            let mut lines = message.lines();
            let value = lines.find_map(|line| line.strip_prefix(name.as_bytes()));
            value.unwrap_or_default().as_bstr().to_string()
        };
        versions.push(Version {
            id: id.to_string(),
            when: UNIX_EPOCH + Duration::from_secs(seconds.try_into().unwrap_or(0)),
            who: match trailer(WHY).as_str() {
                "outside" => Who::Outside,
                _ => Who::Person,
            },
            session: trailer(SESSION),
        });
        next = commit.parent_ids().next().map(|id| id.detach());
    }
    Ok(versions)
}

/// The text of a version.
pub(crate) fn text(path: &Path, id: &str) -> io::Result<String> {
    let repo = open(path)?;
    let id = ObjectId::from_hex(id.as_bytes()).map_err(io::Error::other)?;
    let commit = repo.find_commit(id).map_err(io::Error::other)?;
    let tree = commit.tree().map_err(io::Error::other)?;
    let song = tree.iter().next();
    let song = song.ok_or_else(|| io::Error::other("a version with no song"))?;
    let blob = song.map_err(io::Error::other)?.object();
    let blob = blob.map_err(io::Error::other)?;
    String::from_utf8(blob.data.clone()).map_err(io::Error::other)
}

/// A file's name as Git has it.
pub(crate) fn git_name(name: &std::ffi::OsStr) -> BString {
    <&BStr>::from(std::os::unix::ffi::OsStrExt::as_bytes(name)).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn save(versions: &mut Versions, number: usize) {
        let new = New {
            text: format!("(gain 0.{number})\n"),
            who: Who::Person,
            session: "s".to_owned(),
            when: UNIX_EPOCH + Duration::from_secs(number as u64),
        };
        versions.save(&new).unwrap();
    }

    /// Every version is there, and says what it said.
    fn check(path: &Path, count: usize) {
        let versions = list(path).unwrap();
        assert_eq!(versions.len(), count);
        for (number, version) in versions.iter().rev().enumerate() {
            let expected = format!("(gain 0.{number})\n");
            assert_eq!(text(path, &version.id).unwrap(), expected);
        }
    }

    #[test]
    fn many_versions_are_packed_and_all_still_there() {
        let folder = crate::testing::folder("packed");
        let path = folder.join("history.git");
        let mut versions = Versions::open(&path, "song.airs".into()).unwrap();
        for number in 0..10 {
            save(&mut versions, number);
        }
        let objects = loose(&versions.repo).unwrap();
        assert_eq!(objects.len(), 30);
        let copies = objects.iter().map(|&id| {
            let object = object_path(&versions.repo, id);
            (fs::read(&object).unwrap(), object)
        });
        let copies: Vec<_> = copies.collect();

        versions.pack().unwrap();
        assert!(loose(&versions.repo).unwrap().is_empty());
        check(&path, 10);
        // The repository that packed goes on, and so does a new one.
        save(&mut versions, 10);
        check(&path, 11);

        // Killed after writing the pack, and before deleting the last object:
        // the next time packs that one again.
        for (bytes, object) in &copies[..15] {
            fs::write(object, bytes).unwrap();
        }
        let mut versions = Versions::open(&path, "song.airs".into()).unwrap();
        assert_eq!(versions.loose, 18);
        check(&path, 11);
        versions.pack().unwrap();
        save(&mut versions, 11);
        check(&path, 12);
    }

    #[test]
    fn it_packs_by_itself_and_what_a_killed_process_left_is_cleared() {
        let folder = crate::testing::folder("left");
        let path = folder.join("history.git");
        // Killed while making the repository.
        fs::create_dir_all(folder.join("history.new/objects")).unwrap();
        let mut versions = Versions::open(&path, "song.airs".into()).unwrap();
        save(&mut versions, 0);
        // Killed while moving the branch.
        fs::write(path.join("refs/heads/main.lock"), "").unwrap();
        let mut versions = Versions::open(&path, "song.airs".into()).unwrap();
        versions.loose = LOOSE_MAX - 2;
        save(&mut versions, 1);
        assert_eq!(versions.loose, 0);
        assert!(loose(&versions.repo).unwrap().is_empty());
        check(&path, 2);
    }
}
