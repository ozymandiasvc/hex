use std::cell::RefCell;

use super::*;
use crate::transcription::models::set_test_models_dir;

/// A models folder for one test, deleted with it.
struct Models(PathBuf);

impl Models {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("hex-bundle-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        set_test_models_dir(Some(path.clone()));
        Self(path)
    }
}

impl Drop for Models {
    fn drop(&mut self) {
        set_test_models_dir(None);
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn hex(bytes: &[u8]) -> &'static str {
    let digest: String = Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    digest.leak()
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

const WEIGHTS: &[u8] = b"weights weights weights";
const DETECTOR: &[u8] = b"detector";

fn file(name: &'static str, contents: &[u8]) -> BundleFile {
    let packed = gzip(contents);
    BundleFile {
        remote: name,
        name,
        gz_bytes: packed.len() as u64,
        gz_sha256: hex(&packed),
        bytes: contents.len() as u64,
        sha256: hex(contents),
    }
}

fn bundle_of(files: Vec<BundleFile>) -> ModelBundle {
    ModelBundle {
        folder: "fixture",
        repository: "example/fixture",
        revision: "rev",
        architecture: "fixture",
        files: files.leak(),
    }
}

fn bundle() -> ModelBundle {
    bundle_of(vec![file("weights", WEIGHTS), file("detector", DETECTOR)])
}

/// Serves the fixture files, appending as a resumed download does, and
/// records what was fetched with how much was already there.
#[derive(Default)]
struct Server {
    fetched: RefCell<Vec<(&'static str, u64)>>,
}

impl Server {
    fn serve(&self, file: &BundleFile, partial: &Path, report: &mut dyn FnMut(u64)) -> Result<()> {
        let packed = gzip(if file.name == "weights" {
            WEIGHTS
        } else {
            DETECTOR
        });
        let mut have = fs::read(partial).unwrap_or_default();
        self.fetched
            .borrow_mut()
            .push((file.name, have.len() as u64));
        have.extend_from_slice(&packed[have.len()..]);
        fs::write(partial, &have)?;
        report(have.len() as u64);
        Ok(())
    }
}

fn install(bundle: &ModelBundle, fetch: Fetch<'_>) -> (Result<PathBuf>, u64) {
    let downloaded = AtomicU64::new(0);
    let result = bundle.install_with(
        "Fixture",
        &AtomicBool::new(false),
        &downloaded,
        &AtomicU8::new(0),
        fetch,
    );
    (result, downloaded.load(Ordering::Relaxed))
}

fn names(directory: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn an_install_unpacks_every_file_and_leaves_only_them_and_the_receipt() {
    let _models = Models::new("install");
    let (bundle, server) = (bundle(), Server::default());
    assert!(!bundle.is_installed() && !bundle.is_verified());
    let (result, downloaded) = install(&bundle, &|f, p, r| server.serve(f, p, r));
    let directory = result.unwrap();
    assert_eq!(downloaded, bundle.download_bytes());
    assert_eq!(names(&directory), ["detector", "verified.json", "weights"]);
    assert_eq!(fs::read(directory.join("weights")).unwrap(), WEIGHTS);
    assert!(bundle.is_installed() && bundle.is_verified());
    // Installed: nothing is fetched again.
    let (again, downloaded) = install(&bundle, &|_, _, _| panic!("fetched again"));
    again.unwrap();
    assert_eq!(downloaded, bundle.download_bytes());
}

#[test]
fn a_download_that_fails_its_checksum_installs_nothing() {
    let _models = Models::new("checksum");
    let bundle = bundle();
    let (result, _) = install(&bundle, &|file, partial, _| {
        fs::write(partial, vec![0; file.gz_bytes as usize])?;
        Ok(())
    });
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("checksum mismatch")
    );
    assert!(names(&bundle.directory().unwrap()).is_empty());
}

#[test]
fn contents_larger_or_other_than_pinned_are_refused() {
    let _models = Models::new("contents");
    for (bytes, sha256) in [
        (WEIGHTS.len() as u64 - 1, hex(WEIGHTS)),
        (WEIGHTS.len() as u64 + 1, hex(WEIGHTS)),
        (WEIGHTS.len() as u64, hex(b"other")),
    ] {
        let bundle = bundle_of(vec![BundleFile {
            bytes,
            sha256,
            ..file("weights", WEIGHTS)
        }]);
        let server = Server::default();
        let (result, _) = install(&bundle, &|f, p, r| server.serve(f, p, r));
        assert!(result.is_err());
        let directory = bundle.directory().unwrap();
        assert!(!directory.join("weights").exists());
        assert!(!directory.join("weights.tmp").exists());
        assert!(!bundle.is_verified());
    }
}

#[test]
fn a_truncated_archive_is_refused() {
    let _models = Models::new("truncated");
    let mut packed = gzip(WEIGHTS);
    packed.truncate(packed.len() - 9);
    let bundle = bundle_of(vec![BundleFile {
        gz_bytes: packed.len() as u64,
        gz_sha256: hex(&packed),
        ..file("weights", WEIGHTS)
    }]);
    let (result, _) = install(&bundle, &|_, partial, _| Ok(fs::write(partial, &packed)?));
    assert!(result.is_err());
    assert!(!bundle.is_installed());
}

#[test]
fn an_interrupted_install_resumes_where_it_stopped() {
    let _models = Models::new("resume");
    let (bundle, server) = (bundle(), Server::default());
    let directory = bundle.directory().unwrap();
    // The second file's connection drops after three bytes.
    let (result, downloaded) = install(&bundle, &|file, partial, report| {
        if file.name == "weights" {
            return server.serve(file, partial, report);
        }
        fs::write(partial, &gzip(DETECTOR)[..3])?;
        report(3);
        bail!("the connection dropped")
    });
    assert!(
        result
            .unwrap_err()
            .to_string()
            .starts_with("the connection dropped")
    );
    assert_eq!(downloaded, bundle.files[0].gz_bytes + 3);
    assert_eq!(bundle.bytes_here(&directory), downloaded);
    assert!(!bundle.is_installed());
    server.fetched.borrow_mut().clear();
    install(&bundle, &|f, p, r| server.serve(f, p, r))
        .0
        .unwrap();
    assert_eq!(*server.fetched.borrow(), [("detector", 3)]);
    assert!(bundle.is_verified());
}

#[test]
fn a_damaged_partial_is_fetched_again_from_the_start() {
    let _models = Models::new("partial");
    let (bundle, server) = (bundle(), Server::default());
    let directory = bundle.directory().unwrap();
    fs::create_dir_all(&directory).unwrap();
    fs::write(bundle.files[0].partial(&directory), b"bad").unwrap();
    install(&bundle, &|f, p, r| server.serve(f, p, r))
        .0
        .unwrap();
    assert_eq!(
        *server.fetched.borrow(),
        [("weights", 3), ("weights", 0), ("detector", 0)]
    );
}

#[test]
fn files_without_a_receipt_are_checked_before_they_count_as_ready() {
    let _models = Models::new("receipt");
    let (bundle, server) = (bundle(), Server::default());
    let directory = install(&bundle, &|f, p, r| server.serve(f, p, r))
        .0
        .unwrap();
    let canceled = AtomicBool::new(false);
    // A crash before the receipt: the files are here, unverified.
    fs::remove_file(directory.join(RECEIPT)).unwrap();
    assert!(bundle.is_installed() && !bundle.is_verified());
    bundle.verify("Fixture", &canceled).unwrap();
    assert!(bundle.is_verified());
    // Changed in place at the same size: the receipt no longer covers it.
    std::thread::sleep(std::time::Duration::from_millis(20));
    fs::write(directory.join("detector"), b"DETECTOR").unwrap();
    assert!(bundle.is_installed() && !bundle.is_verified());
    assert!(bundle.verify("Fixture", &canceled).is_err());
    // Installing again replaces only the changed file.
    server.fetched.borrow_mut().clear();
    install(&bundle, &|f, p, r| server.serve(f, p, r))
        .0
        .unwrap();
    assert_eq!(*server.fetched.borrow(), [("detector", 0)]);
    assert_eq!(fs::read(directory.join("detector")).unwrap(), DETECTOR);
}

#[test]
fn a_canceled_install_keeps_its_partial_and_stays_unverified() {
    let _models = Models::new("cancel");
    let (bundle, server) = (bundle(), Server::default());
    let canceled = AtomicBool::new(false);
    let result = bundle.install_with(
        "Fixture",
        &canceled,
        &AtomicU64::new(0),
        &AtomicU8::new(0),
        &|file, partial, report| {
            server.serve(file, partial, report)?;
            canceled.store(true, Ordering::Relaxed);
            Ok(())
        },
    );
    assert!(result.unwrap_err().to_string().contains("canceled"));
    let directory = bundle.directory().unwrap();
    assert_eq!(names(&directory), ["weights.gz.partial"]);
}

#[test]
fn removing_moves_the_folder_and_waits_for_no_download() {
    let models = Models::new("remove");
    let (bundle, server) = (bundle(), Server::default());
    install(&bundle, &|f, p, r| server.serve(f, p, r))
        .0
        .unwrap();
    let lock = lock_downloads(&models.0, &AtomicBool::new(false), || {}).unwrap();
    let refused = bundle.remove(|_| panic!("removed during a download"));
    assert!(refused.unwrap_err().to_string().contains("in progress"));
    drop(lock);
    bundle
        .remove(|folder| Ok(fs::remove_dir_all(folder)?))
        .unwrap();
    assert!(!bundle.is_installed());
    // Nothing installed: nothing to remove.
    bundle.remove(|_| panic!("nothing to remove")).unwrap();
}
