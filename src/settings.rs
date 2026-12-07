use patchbay_core::priorities::{Priorities, PriorityFile};
use std::{
    env, fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

const PRIORITIES: &str = "priorities.json";
pub const DDC_AUDIO: &str = "ddc-audio.json";
const LEGACY: &str = "Audio Switcher";
const MIGRATION: &str = ".settings-migration";

pub struct Settings {
    pub directory: PathBuf,
    priorities_error: Option<io::Error>,
}

impl Settings {
    pub fn load_priorities(self) -> (PriorityFile, Priorities) {
        let path = self.directory.join(PRIORITIES);
        match self.priorities_error {
            Some(error) => (
                PriorityFile::LoadFailed {
                    path,
                    error: format!("Could not copy audio priorities from Device Switcher: {error}"),
                },
                Priorities::default(),
            ),
            None => PriorityFile::load(Ok(path)),
        }
    }
}

pub fn locate() -> Result<Settings, String> {
    let home = env::var_os("HOME")
        .ok_or_else(|| "Could not locate the home directory for audio priorities".to_owned())?;
    Ok(prepare(
        &PathBuf::from(home).join("Library/Application Support"),
    ))
}

fn prepare(support: &Path) -> Settings {
    let current = support.join("Patchbay");
    let priorities_error = migrate(&support.join(LEGACY), &current)
        .err()
        .filter(|error| {
            eprintln!("Could not migrate Patchbay settings: {error}");
            support.join(LEGACY).join(PRIORITIES).exists() && !current.join(PRIORITIES).exists()
        });
    Settings {
        directory: current,
        priorities_error,
    }
}

fn file_type(path: &Path) -> io::Result<Option<fs::FileType>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata.file_type())),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn migrate(legacy: &Path, current: &Path) -> io::Result<()> {
    match fs::metadata(current) {
        Ok(metadata) if !metadata.is_dir() => {
            return Err(io::Error::other("settings path is not a directory"));
        }
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let migration = current.join(MIGRATION);
    if file_type(&migration)?.is_some() {
        return Ok(());
    }
    if !fs::metadata(legacy).is_ok_and(|metadata| metadata.is_dir()) {
        return Ok(());
    }
    fs::create_dir_all(current)?;

    let priorities = copy_missing(legacy, current, PRIORITIES);
    if let Err(error) = copy_missing(legacy, current, DDC_AUDIO) {
        eprintln!("Could not migrate {DDC_AUDIO}: {error}");
        return priorities;
    }
    priorities?;
    if let Err(error) = fs::create_dir(migration) {
        eprintln!("Could not mark settings migration complete: {error}");
    }
    Ok(())
}

fn copy_missing(legacy: &Path, current: &Path, name: &str) -> io::Result<()> {
    let source = legacy.join(name);
    let target = current.join(name);
    if file_type(&target)?.is_some() || file_type(&source)?.is_none() {
        return Ok(());
    }
    if !fs::metadata(&source)?.is_file() {
        return Err(io::Error::other("legacy setting is not a regular file"));
    }
    let mut copy = tempfile::NamedTempFile::new_in(current)?;
    io::copy(&mut fs::File::open(source)?, copy.as_file_mut())?;
    publish(&copy, &target)
}

fn publish(copy: &tempfile::NamedTempFile, target: &Path) -> io::Result<()> {
    copy.as_file().sync_all()?;
    match fs::hard_link(copy.path(), target) {
        Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(()),
        result => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_failure_leaves_the_target_missing_for_retry() {
        use std::os::fd::OwnedFd;

        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join(PRIORITIES);
        let path = tempfile::NamedTempFile::new_in(directory.path())
            .unwrap()
            .into_temp_path();
        let (_reader, writer) = io::pipe().unwrap();
        let copy = tempfile::NamedTempFile::from_parts(fs::File::from(OwnedFd::from(writer)), path);

        assert!(publish(&copy, &target).is_err());
        assert!(!target.exists());
    }

    #[test]
    fn failed_priorities_copy_blocks_automatic_saves_until_the_next_launch() {
        let support = tempfile::tempdir().unwrap();
        let legacy = previous_install(support.path());
        let source = legacy.join(PRIORITIES);
        fs::remove_file(&source).unwrap();
        fs::create_dir(&source).unwrap();

        let current = prepare(support.path());
        let path = current.directory.join(PRIORITIES);
        let (file, _) = current.load_priorities();
        let PriorityFile::LoadFailed {
            path: failed,
            error,
        } = file
        else {
            panic!("failed migration must block automatic saves");
        };
        assert_eq!(failed, path);
        assert!(error.contains("Device Switcher"));
        assert!(error.contains("not a regular file"));
        assert!(!path.exists());

        fs::remove_dir(&source).unwrap();
        fs::write(source, br#"{"compact_rows":true}"#).unwrap();
        let current = prepare(support.path());
        assert!(current.directory.join(MIGRATION).is_dir());
        let (file, priorities) = current.load_priorities();
        assert!(matches!(file, PriorityFile::Ready(saved) if saved == path));
        assert!(priorities.compact_rows);
    }

    fn previous_install(support: &Path) -> PathBuf {
        let legacy = support.join(LEGACY);
        fs::create_dir(&legacy).unwrap();
        fs::write(legacy.join(PRIORITIES), b"old priorities").unwrap();
        fs::write(legacy.join(DDC_AUDIO), b"old levels").unwrap();
        legacy
    }

    #[test]
    fn upgrade_copies_only_known_files_and_keeps_the_originals_independent() {
        let support = tempfile::tempdir().unwrap();
        let legacy = previous_install(support.path());
        fs::write(legacy.join("unrelated"), b"other").unwrap();
        let current = prepare(support.path()).directory;
        assert_eq!(current, support.path().join("Patchbay"));
        assert_eq!(
            fs::read(current.join(PRIORITIES)).unwrap(),
            b"old priorities"
        );
        assert_eq!(fs::read(current.join(DDC_AUDIO)).unwrap(), b"old levels");
        assert!(!current.join("unrelated").exists());
        fs::write(current.join(PRIORITIES), b"new priorities").unwrap();
        fs::remove_file(current.join(DDC_AUDIO)).unwrap();
        prepare(support.path());
        assert!(!current.join(DDC_AUDIO).exists());
        fs::remove_file(current.join(PRIORITIES)).unwrap();
        prepare(support.path());
        assert!(!current.join(PRIORITIES).exists());
        assert!(!current.join(DDC_AUDIO).exists());
        assert_eq!(
            fs::read(legacy.join(PRIORITIES)).unwrap(),
            b"old priorities"
        );
        assert_eq!(fs::read(legacy.join(DDC_AUDIO)).unwrap(), b"old levels");
    }

    #[test]
    fn existing_target_is_preserved_while_missing_settings_migrate() {
        let support = tempfile::tempdir().unwrap();
        previous_install(support.path());
        let current = support.path().join("Patchbay");
        fs::create_dir(&current).unwrap();
        fs::write(current.join(PRIORITIES), b"current").unwrap();
        prepare(support.path());
        assert_eq!(fs::read(current.join(PRIORITIES)).unwrap(), b"current");
        assert_eq!(fs::read(current.join(DDC_AUDIO)).unwrap(), b"old levels");
        assert!(current.join(MIGRATION).is_dir());
    }

    #[test]
    fn unreadable_setting_is_retried_without_replacing_intervening_saves() {
        use std::os::unix::fs::PermissionsExt;

        for (blocked, readable) in [(DDC_AUDIO, PRIORITIES), (PRIORITIES, DDC_AUDIO)] {
            let support = tempfile::tempdir().unwrap();
            let legacy = previous_install(support.path());
            let source = legacy.join(blocked);
            let permissions = fs::metadata(&source).unwrap().permissions();
            fs::set_permissions(&source, fs::Permissions::from_mode(0o000)).unwrap();

            let current = prepare(support.path()).directory;
            assert_eq!(
                fs::read(current.join(readable)).unwrap(),
                fs::read(legacy.join(readable)).unwrap()
            );
            assert!(!current.join(blocked).exists());
            assert!(!current.join(MIGRATION).exists());

            fs::write(current.join(readable), b"saved by Patchbay").unwrap();
            fs::set_permissions(&source, permissions).unwrap();
            prepare(support.path());
            assert_eq!(
                fs::read(current.join(readable)).unwrap(),
                b"saved by Patchbay"
            );
            assert_eq!(
                fs::read(current.join(blocked)).unwrap(),
                fs::read(source).unwrap()
            );
            assert!(current.join(MIGRATION).is_dir());
        }
    }

    #[test]
    fn migration_follows_the_current_settings_directory_symlink() {
        let support = tempfile::tempdir().unwrap();
        previous_install(support.path());
        let managed = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(managed.path(), support.path().join("Patchbay")).unwrap();

        prepare(support.path());

        assert_eq!(
            fs::read(managed.path().join(PRIORITIES)).unwrap(),
            b"old priorities"
        );
        assert_eq!(
            fs::read(managed.path().join(DDC_AUDIO)).unwrap(),
            b"old levels"
        );
        assert!(managed.path().join(MIGRATION).is_dir());
    }

    #[test]
    fn migration_follows_a_symlinked_legacy_settings_directory() {
        let support = tempfile::tempdir().unwrap();
        let managed = tempfile::tempdir().unwrap();
        let legacy = previous_install(managed.path());
        std::os::unix::fs::symlink(&legacy, support.path().join(LEGACY)).unwrap();

        let current = prepare(support.path()).directory;

        assert_eq!(
            fs::read(current.join(PRIORITIES)).unwrap(),
            b"old priorities"
        );
        assert!(current.join(MIGRATION).is_dir());
    }

    #[test]
    fn symlinked_setting_is_copied_as_an_independent_file() {
        let support = tempfile::tempdir().unwrap();
        let legacy = previous_install(support.path());
        let dotfile = support.path().join("managed-priorities");
        fs::rename(legacy.join(PRIORITIES), &dotfile).unwrap();
        std::os::unix::fs::symlink(&dotfile, legacy.join(PRIORITIES)).unwrap();
        let current = prepare(support.path()).directory;
        fs::remove_file(dotfile).unwrap();
        assert_eq!(
            fs::read(current.join(PRIORITIES)).unwrap(),
            b"old priorities"
        );
    }

    #[test]
    fn fresh_install_and_migration_error_still_return_the_settings_location() {
        let support = tempfile::tempdir().unwrap();
        let current = support.path().join("Patchbay");
        assert_eq!(prepare(support.path()).directory, current);
        assert!(!current.exists());
        previous_install(support.path());
        fs::write(&current, b"occupied").unwrap();
        assert_eq!(prepare(support.path()).directory, current);
        assert_eq!(fs::read(current).unwrap(), b"occupied");
    }
}
