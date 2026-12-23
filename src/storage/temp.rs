use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use anyhow::{Result, ensure};
use chrono::{DateTime, TimeDelta, Utc};
use serde::Serialize;

use crate::{storage::validate_hex_string, utils::random::get_random_bytes};

#[derive(Serialize, utoipa::ToSchema)]
pub struct TemporaryFile {
    pub file_id: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Clone)]
pub struct TempStorage {
    path: PathBuf,
    in_use: Arc<Mutex<HashSet<PathBuf>>>,
}

// Reserve inputs and the destination together, without holding the lock while copying.
struct Merge<'a> {
    in_use: &'a Mutex<HashSet<PathBuf>>,
    chunks: Vec<PathBuf>,
    target: PathBuf,
}

impl Drop for Merge<'_> {
    fn drop(&mut self) {
        let mut active = self.in_use.lock().expect("lock poisoned");
        active.remove(&self.target);
        for path in &self.chunks {
            active.remove(path);
        }
    }
}

impl TempStorage {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            path,
            in_use: Arc::default(),
        }
    }

    fn generate_id() -> String {
        hex::encode(get_random_bytes(20))
    }

    pub fn save(&self, content: &[u8]) -> Result<String> {
        let id = Self::generate_id();
        fs::write(self.path.join(&id), content)?;
        Ok(id)
    }

    fn reserve(&self, ids: &[String], target: PathBuf) -> Result<Merge<'_>> {
        let chunks = ids
            .iter()
            .map(|id| Ok(self.path.join(validate_hex_string(id)?)))
            .collect::<Result<Vec<_>>>()?;
        {
            let mut active = self.in_use.lock().expect("lock poisoned");
            ensure!(
                !active.contains(&target) && !chunks.iter().any(|path| active.contains(path)),
                "upload chunk or destination already in use"
            );
            active.insert(target.clone());
            active.extend(chunks.iter().cloned());
        }
        let job = Merge {
            in_use: &self.in_use,
            chunks,
            target,
        };
        ensure!(
            job.chunks.iter().all(|path| path.is_file()),
            "upload chunk not found"
        );
        Ok(job)
    }

    fn copy_chunks(chunks: &[PathBuf], mut output: File) -> Result<()> {
        for path in chunks {
            io::copy(&mut File::open(path)?, &mut output)?;
        }
        output.flush()?;
        Ok(())
    }

    fn remove(path: &Path) {
        if let Err(err) = fs::remove_file(path)
            && err.kind() != io::ErrorKind::NotFound
        {
            log::warn!("failed to remove {}: {err}", path.display());
        }
    }

    pub fn merge(&self, ids: &[String], target: PathBuf) -> Result<()> {
        let job = self.reserve(ids, target)?;
        Self::copy_chunks(&job.chunks, File::create(&job.target)?)?;
        for path in &job.chunks {
            Self::remove(path);
        }
        Ok(())
    }

    pub fn merge_temp(&self, ids: &[String], ttl: TimeDelta) -> Result<TemporaryFile> {
        ensure!(!ids.is_empty(), "chunk_ids must not be empty");
        let files = self.path.join("files");
        fs::create_dir_all(&files)?;

        // Stage next to the chunks so a crash leaves only an expirable chunk.
        let job = self.reserve(ids, self.path.join(Self::generate_id()))?;
        let single = job.chunks.len() == 1;
        let staging = if single {
            &job.chunks[0]
        } else {
            let output = File::create_new(&job.target)?;
            if let Err(err) = Self::copy_chunks(&job.chunks, output) {
                Self::remove(&job.target);
                return Err(err);
            }
            &job.target
        };
        let expires_at = Utc::now() + ttl;
        let file_id = format!("{}-{}", expires_at.timestamp_micros(), Self::generate_id());
        if let Err(err) = fs::rename(staging, files.join(&file_id)) {
            if !single {
                Self::remove(staging);
            }
            return Err(err.into());
        }
        if !single {
            for path in &job.chunks {
                Self::remove(path);
            }
        }
        Ok(TemporaryFile {
            file_id,
            expires_at,
        })
    }

    fn expiry(id: &str) -> Result<DateTime<Utc>> {
        let (timestamp, random) = id
            .split_once('-')
            .ok_or_else(|| anyhow::anyhow!("invalid temporary file id"))?;
        validate_hex_string(random)?;
        DateTime::from_timestamp_micros(timestamp.parse()?)
            .ok_or_else(|| anyhow::anyhow!("invalid temporary file expiry"))
    }

    pub fn open(&self, id: &str) -> Result<File> {
        ensure!(Self::expiry(id)? > Utc::now(), "temporary file expired");
        super::open_regular_file(self.path.join("files").join(id))
    }

    pub fn cleanup(&self, chunk_ttl: TimeDelta) -> Result<()> {
        let now = Utc::now();
        let cutoff = now - chunk_ttl;
        for entry in fs::read_dir(&self.path)? {
            let entry = entry?;
            if validate_hex_string(&entry.file_name().to_string_lossy()).is_err() {
                continue;
            }
            let modified = match entry.metadata() {
                Ok(metadata) => metadata.modified()?,
                Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
                Err(err) => return Err(err.into()),
            };
            if DateTime::<Utc>::from(modified) <= cutoff {
                let path = entry.path();
                let active = self.in_use.lock().expect("lock poisoned");
                if !active.contains(&path) {
                    Self::remove(&path);
                }
            }
        }
        let files = self.path.join("files");
        if files.is_dir() {
            for entry in fs::read_dir(files)? {
                let entry = entry?;
                if Self::expiry(&entry.file_name().to_string_lossy())
                    .is_ok_and(|expiry| expiry <= now)
                {
                    Self::remove(&entry.path());
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_and_cleanup_skip_only_the_files_in_use() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("temp-storage-{}", TempStorage::generate_id()));
        fs::create_dir(&dir)?;
        let storage = TempStorage::new(dir.clone());
        let chunks = [storage.save(b"first")?];
        let target = dir.join("output");
        let job = storage.reserve(&chunks, target.clone())?;
        File::open(&job.chunks[0])?.set_modified(std::time::UNIX_EPOCH)?;

        let other = storage.clone();
        let ttl = TimeDelta::minutes(1);
        let second = [other.save(b"second")?];
        assert!(other.merge_temp(&chunks, ttl).is_err());
        assert!(other.merge(&second, target.clone()).is_err());
        let file = other.merge_temp(&second, ttl)?;
        other.cleanup(ttl)?;
        assert_eq!(io::read_to_string(other.open(&file.file_id)?)?, "second");

        drop(job);
        storage.merge(&chunks, target.clone())?;
        assert_eq!(fs::read(target)?, b"first");
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn cleanup_reclaims_expired_files_and_abandoned_chunks_but_preserves_active_files() -> Result<()>
    {
        let dir = std::env::temp_dir().join(format!("temp-storage-{}", TempStorage::generate_id()));
        fs::create_dir(&dir)?;
        let storage = TempStorage::new(dir.clone());
        let stale = storage.save(b"abandoned")?;
        File::open(dir.join(&stale))?.set_modified(std::time::UNIX_EPOCH)?;
        let expired = storage.merge_temp(&[storage.save(b"old")?], TimeDelta::seconds(-1))?;
        let file = storage.merge_temp(
            &[storage.save(b"a")?, storage.save(b"b")?],
            TimeDelta::hours(1),
        )?;

        let reopened = TempStorage::new(dir.clone());
        assert!(reopened.open(&expired.file_id).is_err());
        reopened.cleanup(TimeDelta::minutes(1))?;
        assert!(!dir.join("files").join(expired.file_id).exists());
        assert!(!dir.join(stale).exists());
        assert_eq!(io::read_to_string(reopened.open(&file.file_id)?)?, "ab");
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
