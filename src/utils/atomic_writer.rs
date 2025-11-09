use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub struct AtomicWriter {
    target: PathBuf,
    tmp_path: PathBuf,
    file: Option<File>,
    committed: bool,
}

impl AtomicWriter {
    pub fn new<P: AsRef<Path>>(target: P) -> io::Result<Self> {
        let target = target.as_ref().to_path_buf();
        let dir = target
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let mut last_err = None;

        for _ in 0..16 {
            let tmp_path = dir.join(tmp_file_name(&target));
            match open_temp(&tmp_path) {
                Ok(file) => {
                    return Ok(Self {
                        target,
                        tmp_path,
                        file: Some(file),
                        committed: false,
                    });
                }
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                    last_err = Some(err);
                    continue;
                }
                Err(err) => return Err(err),
            }
        }

        Err(last_err.unwrap_or_else(|| {
            io::Error::new(
                io::ErrorKind::AlreadyExists,
                "failed to create unique temporary file",
            )
        }))
    }

    pub fn commit(mut self) -> io::Result<()> {
        if let Some(mut file) = self.file.take() {
            file.flush()?;
            file.sync_all()?;
        }
        fs::rename(&self.tmp_path, &self.target)?;
        sync_parent(&self.target)?;
        self.committed = true;
        Ok(())
    }
}

impl Write for AtomicWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.file
            .as_mut()
            .ok_or_else(|| io::Error::new(io::ErrorKind::BrokenPipe, "writer already committed"))?
            .write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file
            .as_mut()
            .ok_or_else(|| io::Error::new(io::ErrorKind::BrokenPipe, "writer already committed"))?
            .flush()
    }
}

impl Drop for AtomicWriter {
    fn drop(&mut self) {
        if !self.committed {
            let _ = self.file.take();
            let _ = fs::remove_file(&self.tmp_path);
        }
    }
}

fn open_temp(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

fn tmp_file_name(target: &Path) -> String {
    let base = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("sherpa");
    let counter = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!(".{base}.{pid}.{nanos}.{counter}.tmp")
}

fn sync_parent(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        if let Some(parent) = path.parent() {
            if parent.as_os_str().is_empty() {
                return Ok(());
            }
            if let Ok(dir) = File::open(parent) {
                dir.sync_all()?;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::AtomicWriter;
    use std::fs;
    use std::io::Write;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir() -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("sherpa_atomic_test_{nanos}"));
        fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[test]
    fn commit_writes_file_and_cleans_temp() {
        let dir = temp_dir();
        let path = dir.join("output.json");
        {
            let mut writer = AtomicWriter::new(&path).expect("create writer");
            writer
                .write_all(b"{\"envelope\":{},\"body\":{}}")
                .expect("write data");
            writer.commit().expect("commit succeeds");
        }

        let contents = fs::read_to_string(&path).expect("read file");
        assert_eq!(contents, "{\"envelope\":{},\"body\":{}}");

        let tmp_leftovers: Vec<_> = fs::read_dir(&dir)
            .expect("read dir")
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let name = entry.file_name();
                let name = name.to_string_lossy();
                name.contains(".tmp").then_some(name.to_string())
            })
            .collect();
        assert!(
            tmp_leftovers.is_empty(),
            "tmp files should be cleaned up, found: {tmp_leftovers:?}"
        );

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn drop_without_commit_removes_temp() {
        let dir = temp_dir();
        let path = dir.join("result.json");
        {
            let mut writer = AtomicWriter::new(&path).expect("create writer");
            writer.write_all(b"partial").expect("write data");
            // drop without commit
        }

        assert!(
            !path.exists(),
            "target file should not exist when commit is skipped"
        );

        let leftovers: Vec<_> = fs::read_dir(&dir)
            .expect("read dir")
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let name = entry.file_name();
                let name = name.to_string_lossy();
                name.contains(".tmp").then_some(name.to_string())
            })
            .collect();
        assert!(
            leftovers.is_empty(),
            "temp artifacts should be removed, found: {leftovers:?}"
        );

        fs::remove_dir_all(&dir).ok();
    }
}
