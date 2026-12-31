//! Models made of several pinned files, installed and removed as one.
//!
//! A bundle lives in `models/<folder>/<revision>/`. Each file downloads as a
//! `.gz.partial`, is checked against its pinned size and SHA-256, and is
//! decompressed beside its final name before a rename. The receipt is written
//! last, so a crash at any point leaves a bundle that isn't verified and that
//! the next install completes from what is already here.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};

use color_eyre::eyre::{Result, WrapErr, bail, eyre};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::models::{
    ModelPreparationStage, check_canceled, download_failed, lock_downloads, lock_for_removal,
    models_dir, modified_ns, sha256_hex, write_json_atomically,
};
use crate::durable::{rename_atomic, sync_directory, sync_file};

const RECEIPT: &str = "verified.json";

/// One gzip file of a bundle, and what it decompresses to.
pub struct BundleFile {
    /// Its path in the repository, ending in `.gz`.
    pub remote: &'static str,
    /// Its decompressed name in the bundle's folder.
    pub name: &'static str,
    pub gz_bytes: u64,
    pub gz_sha256: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

/// Several files of one repository revision that only work together.
pub struct ModelBundle {
    /// Its folder in Hex's models folder.
    pub folder: &'static str,
    pub repository: &'static str,
    pub revision: &'static str,
    pub architecture: &'static str,
    pub files: &'static [BundleFile],
}

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Receipt {
    revision: String,
    files: Vec<ReceiptFile>,
}

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
struct ReceiptFile {
    name: String,
    bytes: u64,
    sha256: String,
    modified_ns: u64,
}

/// Fetches one file into the partial path, reporting the partial's length.
type Fetch<'a> = &'a dyn Fn(&BundleFile, &Path, &mut dyn FnMut(u64)) -> Result<()>;

impl BundleFile {
    fn partial(&self, directory: &Path) -> PathBuf {
        directory.join(format!("{}.gz.partial", self.name))
    }

    fn is_present(&self, directory: &Path) -> bool {
        fs::metadata(directory.join(self.name))
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() == self.bytes)
    }
}

impl ModelBundle {
    /// What an install downloads.
    pub fn download_bytes(&self) -> u64 {
        self.files.iter().map(|file| file.gz_bytes).sum()
    }

    /// The folder holding the decompressed files.
    pub fn directory(&self) -> Result<PathBuf> {
        Ok(models_dir()?.join(self.folder).join(self.revision))
    }

    fn url(&self, file: &BundleFile) -> String {
        format!(
            "{}/{}/resolve/{}/{}",
            super::hf_endpoint::endpoint(),
            self.repository,
            self.revision,
            file.remote
        )
    }

    /// Whether every file is here at its size.
    pub(super) fn is_installed(&self) -> bool {
        self.directory()
            .is_ok_and(|directory| self.files.iter().all(|file| file.is_present(&directory)))
    }

    /// Whether every file is the one its checksum was last checked for.
    pub(super) fn is_verified(&self) -> bool {
        self.directory()
            .is_ok_and(|directory| self.receipt_matches(&directory))
    }

    /// Checks the installed files again unless the receipt still covers them.
    pub(super) fn verify(&self, name: &str, canceled: &AtomicBool) -> Result<PathBuf> {
        let directory = self.directory()?;
        if !self.is_installed() {
            bail!("{name} is no longer installed. Open Settings to download it.");
        }
        let _lock = lock_downloads(&models_dir()?, canceled, || {})?;
        if !self.receipt_matches(&directory) {
            for file in self.files {
                if sha256_hex(&directory.join(file.name), Some(canceled))? != file.sha256 {
                    bail!("checksum mismatch for {name} ({})", file.name);
                }
            }
            self.write_receipt(&directory)?;
        }
        Ok(directory)
    }

    /// Downloads what is missing and returns the bundle's folder.
    pub(super) fn download(
        &self,
        name: &str,
        canceled: &AtomicBool,
        downloaded: &AtomicU64,
        stage: &AtomicU8,
    ) -> Result<PathBuf> {
        let user_agent = format!("hex/{}", crate::VERSION);
        self.install_with(
            name,
            canceled,
            downloaded,
            stage,
            &|file, partial, report| {
                crate::net::download(
                    &crate::net::Download {
                        url: &self.url(file),
                        user_agent: &user_agent,
                        size: Some(file.gz_bytes),
                        canceled: Some(canceled),
                    },
                    partial,
                    report,
                )
            },
        )
    }

    /// [`Self::download`] with the transfer handed in, so tests need no network.
    fn install_with(
        &self,
        name: &str,
        canceled: &AtomicBool,
        downloaded: &AtomicU64,
        stage: &AtomicU8,
        fetch: Fetch<'_>,
    ) -> Result<PathBuf> {
        ModelPreparationStage::Downloading.store(stage);
        check_canceled(canceled)?;
        let models = models_dir()?;
        let directory = self.directory()?;
        fs::create_dir_all(&directory)?;
        // The process holding the lock may be installing this bundle: what it
        // has written is this install's progress too.
        let _lock = lock_downloads(&models, canceled, || {
            downloaded.store(self.bytes_here(&directory), Ordering::Relaxed);
        })?;
        if self.receipt_matches(&directory) {
            downloaded.store(self.download_bytes(), Ordering::Relaxed);
            return Ok(directory);
        }
        self.check_space(name, &directory)?;
        // Until every file is checked again, no receipt vouches for them.
        remove_if_present(&directory.join(RECEIPT))?;
        let mut finished = 0;
        for file in self.files {
            check_canceled(canceled)?;
            self.install_file(file, name, &directory, canceled, stage, fetch, &|bytes| {
                downloaded.store(finished + bytes.min(file.gz_bytes), Ordering::Relaxed);
            })?;
            finished += file.gz_bytes;
            downloaded.store(finished, Ordering::Relaxed);
        }
        sync_directory(&directory)?;
        self.write_receipt(&directory)?;
        Ok(directory)
    }

    #[allow(clippy::too_many_arguments)]
    fn install_file(
        &self,
        file: &BundleFile,
        name: &str,
        directory: &Path,
        canceled: &AtomicBool,
        stage: &AtomicU8,
        fetch: Fetch<'_>,
        progress: &dyn Fn(u64),
    ) -> Result<()> {
        let destination = directory.join(file.name);
        if file.is_present(directory) {
            ModelPreparationStage::Verifying.store(stage);
            if sha256_hex(&destination, Some(canceled))? == file.sha256 {
                return Ok(());
            }
            tracing::warn!(file = file.name, "replacing an invalid model file");
        }
        let partial = file.partial(directory);
        // A finished partial that fails its check is dropped and fetched once more.
        for resumed in [true, false] {
            let had = fs::metadata(&partial).map_or(0, |metadata| metadata.len());
            if had > file.gz_bytes {
                fs::remove_file(&partial)?;
            }
            ModelPreparationStage::Downloading.store(stage);
            if let Err(error) = fetch(file, &partial, &mut |bytes| progress(bytes)) {
                check_canceled(canceled)?;
                return Err(download_failed(&error));
            }
            check_canceled(canceled)?;
            ModelPreparationStage::Verifying.store(stage);
            let length = fs::metadata(&partial)?.len();
            if length == file.gz_bytes && sha256_hex(&partial, Some(canceled))? == file.gz_sha256 {
                break;
            }
            fs::remove_file(&partial)?;
            if !(resumed && had > 0) {
                bail!("checksum mismatch for {name} ({})", file.remote);
            }
        }
        let staging = directory.join(format!("{}.tmp", file.name));
        let unpacked = decompress(&partial, &staging, file, canceled)
            .wrap_err_with(|| format!("could not unpack {name} ({})", file.remote))
            .and_then(|()| Ok(rename_atomic(&staging, &destination)?));
        if let Err(error) = unpacked {
            let _ = fs::remove_file(&staging);
            return Err(error);
        }
        remove_if_present(&partial)
    }

    /// Moves the bundle to the Trash. Refuses while a download is running.
    pub(super) fn remove(&self, move_to_trash: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
        let models = models_dir()?;
        let folder = models.join(self.folder);
        if !folder.is_dir() {
            return Ok(());
        }
        let _lock = lock_for_removal(&models)?;
        move_to_trash(&folder)
            .wrap_err_with(|| format!("could not delete {}", folder.display()))?;
        sync_directory(&models)?;
        Ok(())
    }

    /// How much of the download the folder already holds.
    fn bytes_here(&self, directory: &Path) -> u64 {
        self.files
            .iter()
            .map(|file| {
                if file.is_present(directory) {
                    file.gz_bytes
                } else {
                    fs::metadata(file.partial(directory))
                        .map_or(0, |metadata| metadata.len().min(file.gz_bytes))
                }
            })
            .sum()
    }

    /// Fails before downloading when the disk can't hold the missing files,
    /// packed and unpacked.
    fn check_space(&self, name: &str, directory: &Path) -> Result<()> {
        let Ok(available) = fs2::available_space(directory) else {
            return Ok(());
        };
        let needed: u64 = self
            .files
            .iter()
            .filter(|file| !file.is_present(directory))
            .map(|file| file.gz_bytes + file.bytes)
            .sum();
        if available < needed {
            bail!(
                "{name} needs {} MB of free disk space",
                needed.div_ceil(1_000_000)
            );
        }
        Ok(())
    }

    /// What the receipt must say for the files on disk now.
    fn expected_receipt(&self, directory: &Path) -> Option<Receipt> {
        let files = self
            .files
            .iter()
            .map(|file| {
                let metadata = fs::metadata(directory.join(file.name)).ok()?;
                (metadata.len() == file.bytes).then_some(())?;
                Some(ReceiptFile {
                    name: file.name.into(),
                    bytes: file.bytes,
                    sha256: file.sha256.into(),
                    modified_ns: modified_ns(&metadata)?,
                })
            })
            .collect::<Option<_>>()?;
        Some(Receipt {
            revision: self.revision.into(),
            files,
        })
    }

    fn receipt_matches(&self, directory: &Path) -> bool {
        let Some(expected) = self.expected_receipt(directory) else {
            return false;
        };
        fs::read(directory.join(RECEIPT))
            .ok()
            .and_then(|data| serde_json::from_slice::<Receipt>(&data).ok())
            .is_some_and(|receipt| receipt == expected)
    }

    fn write_receipt(&self, directory: &Path) -> Result<()> {
        let receipt = self
            .expected_receipt(directory)
            .ok_or_else(|| eyre!("a model file changed while it was being checked"))?;
        write_json_atomically(&directory.join(RECEIPT), &receipt)
    }
}

fn remove_if_present(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

/// Unpacks `packed` into `staging`, never writing past the pinned size, and
/// checks what came out.
fn decompress(
    packed: &Path,
    staging: &Path,
    file: &BundleFile,
    canceled: &AtomicBool,
) -> Result<()> {
    let mut reader = flate2::read::GzDecoder::new(std::io::BufReader::new(File::open(packed)?))
        .take(file.bytes + 1);
    let mut writer = File::create(staging)?;
    let mut digest = Sha256::new();
    let mut written = 0;
    let mut buffer = vec![0_u8; 1024 * 1024];
    loop {
        check_canceled(canceled)?;
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        written += read as u64;
        if written > file.bytes {
            bail!("it is larger than {} bytes", file.bytes);
        }
        digest.update(&buffer[..read]);
        writer.write_all(&buffer[..read])?;
    }
    drop(writer);
    let sha256: String = digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if written != file.bytes || sha256 != file.sha256 {
        bail!("its contents don't match the pinned checksum");
    }
    sync_file(staging)?;
    Ok(())
}

#[cfg(test)]
#[path = "model_bundle_tests.rs"]
mod tests;
