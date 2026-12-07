use std::ffi::{CStr, OsStr};
use std::fs::{self, Metadata};
use std::os::unix::{ffi::OsStrExt, fs::MetadataExt};
use std::path::{Path, PathBuf};
use std::ptr::{self, NonNull};
use std::sync::LazyLock;

use objc2_core_foundation::{CFNumber, CFRetained, CFString, CFType, CFURL, Type};
use objc2_security::{
    SecCSFlags, SecCode, SecCodeSignatureFlags, SecRequirement, SecStaticCode, errSecCSUnsigned,
    kSecCSCheckAllArchitectures, kSecCSSigningInformation, kSecCSStrictValidate, kSecCodeInfoFlags,
    kSecCodeInfoTeamIdentifier,
};

pub(super) fn packaged() -> Option<&'static Path> {
    static HELPER: LazyLock<Option<VerifiedHelper>> = LazyLock::new(|| {
        VerifiedHelper::new(&process_executable()?, signing_team, verify_signature)
    });
    HELPER.as_ref()?.path()
}

fn process_executable() -> Option<PathBuf> {
    let mut path = [0; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let len =
        unsafe { libc::proc_pidpath(libc::getpid(), path.as_mut_ptr().cast(), path.len() as u32) };
    if len <= 0 {
        return None;
    }
    let path = CStr::from_bytes_until_nul(&path).ok()?;
    Some(OsStr::from_bytes(path.to_bytes()).into())
}

struct VerifiedHelper {
    path: PathBuf,
    metadata: Metadata,
}

impl VerifiedHelper {
    fn new(
        executable: &Path,
        signing_team: impl FnOnce() -> Result<Option<String>, ()>,
        verify_signature: impl FnOnce(&Path, &str) -> Result<(), ()>,
    ) -> Option<Self> {
        let executable = executable.canonicalize().ok()?;
        let macos = executable.parent()?;
        if !macos.ends_with("Contents/MacOS") {
            return None;
        }
        let path = macos.parent()?.join("Helpers/m1ddc");
        let metadata = helper_metadata(&path)?;
        if let Some(team) = signing_team().ok()? {
            verify_signature(&path, &team).ok()?;
        }
        Some(Self { path, metadata })
    }

    fn path(&self) -> Option<&Path> {
        // An update can replace the bundle while the old app is still running.
        let current = helper_metadata(&self.path)?;
        let original = &self.metadata;
        (current.dev() == original.dev()
            && current.ino() == original.ino()
            && current.ctime() == original.ctime()
            && current.ctime_nsec() == original.ctime_nsec())
        .then_some(&self.path)
    }
}

fn helper_metadata(path: &Path) -> Option<Metadata> {
    if path.canonicalize().ok()? != path {
        return None;
    }
    let metadata = fs::symlink_metadata(path).ok()?;
    metadata.is_file().then_some(metadata)
}

// Security.framework's Create and Copy functions return an owned reference on success.
unsafe fn copy_object<T: Type>(
    copy: impl FnOnce(NonNull<*const T>) -> i32,
) -> Result<CFRetained<T>, ()> {
    let mut raw = ptr::null();
    if copy(NonNull::from(&mut raw)) != 0 {
        return Err(());
    }
    let raw = NonNull::new(raw.cast_mut()).ok_or(())?;
    Ok(unsafe { CFRetained::from_raw(raw) })
}

fn signing_team() -> Result<Option<String>, ()> {
    let code: CFRetained<SecCode> =
        unsafe { copy_object(|out| SecCode::copy_self(SecCSFlags::DefaultFlags, out.cast()))? };
    match unsafe { code.check_validity(SecCSFlags::DefaultFlags, None) } {
        0 => {}
        status if status == errSecCSUnsigned => return Ok(None),
        _ => return Err(()),
    }
    let static_code =
        unsafe { copy_object(|out| code.copy_static_code(SecCSFlags::DefaultFlags, out))? };
    team_from_signature(&static_code)
}

fn team_from_signature(code: &SecStaticCode) -> Result<Option<String>, ()> {
    let info = unsafe {
        copy_object(|out| {
            SecCode::copy_signing_information(code, SecCSFlags(kSecCSSigningInformation), out)
        })?
    };
    let info = unsafe { info.cast_unchecked::<CFString, CFType>() };
    if let Some(team) = info.get(unsafe { kSecCodeInfoTeamIdentifier }) {
        let team = team.downcast_ref::<CFString>().ok_or(())?.to_string();
        if team.is_empty() || !team.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(());
        }
        return Ok(Some(team));
    }
    let flags = info.get(unsafe { kSecCodeInfoFlags }).ok_or(())?;
    let flags = flags
        .downcast_ref::<CFNumber>()
        .and_then(CFNumber::as_i32)
        .ok_or(())?;
    if SecCodeSignatureFlags(flags as u32).contains(SecCodeSignatureFlags::Adhoc) {
        Ok(None)
    } else {
        Err(())
    }
}

fn verify_signature(path: &Path, team: &str) -> Result<(), ()> {
    let url = CFURL::from_file_path(path).ok_or(())?;
    let text = CFString::from_str(&format!(
        r#"anchor apple generic and certificate leaf[subject.OU] = "{team}""#
    ));
    unsafe {
        let code = copy_object(|out| {
            SecStaticCode::create_with_path(&url, SecCSFlags::DefaultFlags, out)
        })?;
        let requirement: CFRetained<SecRequirement> = copy_object(|out| {
            SecRequirement::create_with_string(&text, SecCSFlags::DefaultFlags, out.cast())
        })?;
        let flags = SecCSFlags(kSecCSCheckAllArchitectures | kSecCSStrictValidate);
        match code.check_validity(flags, Some(&requirement)) {
            0 => Ok(()),
            _ => Err(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use tempfile::{TempDir, tempdir};

    struct Bundle {
        _dir: TempDir,
        executable: PathBuf,
        helper: PathBuf,
    }

    impl Bundle {
        fn new() -> Self {
            let dir = tempdir().unwrap();
            let contents = dir.path().canonicalize().unwrap().join("Contents");
            fs::create_dir_all(contents.join("MacOS")).unwrap();
            fs::create_dir(contents.join("Helpers")).unwrap();
            let executable = contents.join("MacOS/patchbay");
            let helper = contents.join("Helpers/m1ddc");
            fs::write(&executable, []).unwrap();
            fs::write(&helper, []).unwrap();
            Self {
                _dir: dir,
                executable,
                helper,
            }
        }
    }

    fn local(executable: &Path) -> Option<VerifiedHelper> {
        VerifiedHelper::new(
            executable,
            || Ok(None),
            |_, _| panic!("unexpected signature check"),
        )
    }

    #[test]
    fn resolves_the_executable_before_finding_its_helper() {
        let bundle = Bundle::new();
        let launch_dir = tempdir().unwrap();
        let alias = launch_dir.path().join("patchbay");
        symlink(&bundle.executable, &alias).unwrap();
        assert_eq!(local(&alias).unwrap().path(), Some(bundle.helper.as_path()));
        assert!(local(&bundle.helper).is_none());
    }

    #[test]
    fn rejects_missing_symlinked_and_non_regular_helpers() {
        let bundle = Bundle::new();
        fs::remove_file(&bundle.helper).unwrap();
        assert!(local(&bundle.executable).is_none());
        symlink(&bundle.executable, &bundle.helper).unwrap();
        assert!(local(&bundle.executable).is_none());
        fs::remove_file(&bundle.helper).unwrap();
        fs::create_dir(&bundle.helper).unwrap();
        assert!(local(&bundle.executable).is_none());
    }

    #[test]
    fn rejects_a_symlinked_helpers_directory() {
        let bundle = Bundle::new();
        let helpers = bundle.helper.parent().unwrap();
        let moved = tempdir().unwrap();
        let target = moved.path().join("Helpers");
        fs::rename(helpers, &target).unwrap();
        symlink(target, helpers).unwrap();
        assert!(local(&bundle.executable).is_none());
    }

    #[test]
    fn requires_a_valid_helper_for_the_apps_team_and_fails_closed_on_errors() {
        let bundle = Bundle::new();
        let signed = || Ok(Some("TESTTEAM01".to_owned()));
        let verified = VerifiedHelper::new(&bundle.executable, signed, |path, team| {
            assert_eq!(path, bundle.helper);
            assert_eq!(team, "TESTTEAM01");
            Ok(())
        })
        .unwrap();
        assert_eq!(verified.path(), Some(bundle.helper.as_path()));
        assert!(VerifiedHelper::new(&bundle.executable, signed, |_, _| Err(())).is_none());
        assert!(VerifiedHelper::new(&bundle.executable, || Err(()), |_, _| panic!()).is_none());
        let replacement = bundle.helper.with_extension("new");
        fs::write(&replacement, []).unwrap();
        fs::rename(replacement, &bundle.helper).unwrap();
        assert!(verified.path().is_none());
    }

    #[test]
    fn reads_the_running_tests_identity_and_rejects_an_unrelated_team() {
        let executable = process_executable().unwrap();
        assert_eq!(
            executable,
            std::env::current_exe().unwrap().canonicalize().unwrap()
        );
        signing_team().unwrap();
        assert!(verify_signature(&executable, "TESTTEAM01").is_err());
    }

    #[test]
    #[ignore = "requires a local nix build .#app"]
    fn accepts_the_built_ad_hoc_bundle() {
        let bundle = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../result");
        let executable = bundle.join("Contents/MacOS/patchbay");
        let url = CFURL::from_file_path(&executable).unwrap();
        let code = unsafe {
            copy_object(|out| SecStaticCode::create_with_path(&url, SecCSFlags::DefaultFlags, out))
        }
        .unwrap();
        assert_eq!(team_from_signature(&code), Ok(None));
        let verified =
            VerifiedHelper::new(&executable, || team_from_signature(&code), verify_signature)
                .unwrap();
        assert_eq!(
            verified.path().unwrap(),
            bundle
                .canonicalize()
                .unwrap()
                .join("Contents/Helpers/m1ddc")
        );
    }
}
