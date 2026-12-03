use sha2::{Digest, Sha256};
use std::fmt;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};

pub const MIB: usize = 1 << 20;
const BLOCK: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Writing,
    Verifying,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verified {
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Debug)]
pub enum WriteError {
    Cancelled,
    Source(String),
    Device(String),
    Short { want: u64, got: u64 },
    Mismatch(String),
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WriteError::Cancelled => {
                write!(
                    f,
                    "stopped before the end, the stick holds a partial image and will not boot"
                )
            }
            WriteError::Source(e) => {
                write!(f, "the image could not be read to the end: {e}. The stick is not ready")
            }
            WriteError::Device(e) => write!(f, "the drive refused the write: {e}"),
            WriteError::Short { want, got } => {
                write!(f, "the image ended after {got} of {want} bytes. The stick is not ready")
            }
            WriteError::Mismatch(what) => {
                write!(f, "the stick does not read back what was written: {what}")
            }
        }
    }
}

pub trait Device: Read + Write + Seek {
    fn settle(&mut self) -> io::Result<()>;
}

impl Device for File {
    fn settle(&mut self) -> io::Result<()> {
        self.flush()?;
        #[cfg(target_os = "macos")]
        let _ = self.sync_all();
        #[cfg(not(target_os = "macos"))]
        self.sync_all()?;
        #[cfg(target_os = "macos")]
        {
            use std::os::fd::AsRawFd;
            unsafe {
                libc::fcntl(self.as_raw_fd(), libc::F_FULLFSYNC);
            }
        }
        #[cfg(target_os = "linux")]
        {
            use std::os::fd::AsRawFd;
            unsafe {
                libc::posix_fadvise(self.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED);
            }
        }
        Ok(())
    }
}

fn fill(src: &mut impl Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut got = 0;
    while got < buf.len() {
        match src.read(&mut buf[got..]) {
            Ok(0) => break,
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(got)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

struct Ends {
    head: Vec<u8>,
    tail: Vec<u8>,
}

impl Ends {
    fn new() -> Ends {
        Ends { head: Vec::new(), tail: Vec::new() }
    }

    fn feed(&mut self, chunk: &[u8]) {
        if self.head.len() < MIB {
            let take = (MIB - self.head.len()).min(chunk.len());
            self.head.extend_from_slice(&chunk[..take]);
        }
        self.tail.extend_from_slice(chunk);
        if self.tail.len() > MIB {
            let cut = self.tail.len() - MIB;
            self.tail.drain(..cut);
        }
    }
}

pub fn write_and_verify<R: Read, D: Device>(
    mut src: R,
    dev: &mut D,
    expect: Option<u64>,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(Phase, u64, u64),
) -> Result<Verified, WriteError> {
    let total = expect.unwrap_or(0);
    let mut hash = Sha256::new();
    let mut ends = Ends::new();
    let mut buf = vec![0u8; MIB];
    let mut written = 0u64;
    dev.seek(SeekFrom::Start(0)).map_err(|e| WriteError::Device(e.to_string()))?;
    loop {
        if cancelled() {
            return Err(WriteError::Cancelled);
        }
        let n = fill(&mut src, &mut buf).map_err(|e| WriteError::Source(e.to_string()))?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        ends.feed(&buf[..n]);
        let padded = n.div_ceil(BLOCK) * BLOCK;
        buf[n..padded].fill(0);
        dev.write_all(&buf[..padded]).map_err(|e| WriteError::Device(e.to_string()))?;
        written += n as u64;
        progress(Phase::Writing, written, total.max(written));
        if n < MIB {
            break;
        }
    }
    if written == 0 {
        return Err(WriteError::Short { want: total, got: 0 });
    }
    if let Some(want) = expect.filter(|w| *w != written) {
        return Err(WriteError::Short { want, got: written });
    }
    dev.settle().map_err(|e| WriteError::Device(e.to_string()))?;
    let sha256 = hex(&hash.finalize());
    verify(dev, written, &sha256, &ends, cancelled, progress)?;
    Ok(Verified { bytes: written, sha256 })
}

fn verify<D: Device>(
    dev: &mut D,
    len: u64,
    want: &str,
    ends: &Ends,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(Phase, u64, u64),
) -> Result<(), WriteError> {
    let bad = |e: io::Error| WriteError::Device(format!("read back failed: {e}"));
    dev.seek(SeekFrom::Start(0)).map_err(bad)?;
    let mut hash = Sha256::new();
    let mut head = Vec::new();
    let mut tail: Vec<u8> = Vec::new();
    let mut buf = vec![0u8; MIB];
    let mut seen = 0u64;
    while seen < len {
        if cancelled() {
            return Err(WriteError::Cancelled);
        }
        let want_now = ((len - seen) as usize).min(MIB);
        let aligned = want_now.div_ceil(BLOCK) * BLOCK;
        dev.read_exact(&mut buf[..aligned]).map_err(bad)?;
        hash.update(&buf[..want_now]);
        if head.len() < MIB {
            let take = (MIB - head.len()).min(want_now);
            head.extend_from_slice(&buf[..take]);
        }
        tail.extend_from_slice(&buf[..want_now]);
        if tail.len() > MIB {
            let cut = tail.len() - MIB;
            tail.drain(..cut);
        }
        seen += want_now as u64;
        progress(Phase::Verifying, seen, len);
    }
    if head != ends.head {
        return Err(WriteError::Mismatch("the first megabyte differs".into()));
    }
    if tail != ends.tail {
        return Err(WriteError::Mismatch("the last megabyte differs".into()));
    }
    if hex(&hash.finalize()) != want {
        return Err(WriteError::Mismatch("the contents differ from the image".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bench-stick-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn pattern(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i.wrapping_mul(31) ^ (i >> 7)) as u8).collect()
    }

    fn target(dir: &std::path::Path, len: u64) -> File {
        let f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(dir.join("device.img"))
            .unwrap();
        f.set_len(len).unwrap();
        f
    }

    struct Corrupting {
        file: File,
        at: u64,
    }

    impl Read for Corrupting {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            self.file.read(b)
        }
    }

    impl Write for Corrupting {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            self.file.write(b)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.file.flush()
        }
    }

    impl Seek for Corrupting {
        fn seek(&mut self, p: SeekFrom) -> io::Result<u64> {
            self.file.seek(p)
        }
    }

    impl Device for Corrupting {
        fn settle(&mut self) -> io::Result<()> {
            self.file.sync_all()?;
            let mut one = [0u8; 1];
            self.file.seek(SeekFrom::Start(self.at))?;
            self.file.read_exact(&mut one)?;
            one[0] ^= 0x01;
            self.file.seek(SeekFrom::Start(self.at))?;
            self.file.write_all(&one)
        }
    }

    fn run(
        data: &[u8],
        dev: &mut impl Device,
        expect: Option<u64>,
    ) -> Result<Verified, WriteError> {
        write_and_verify(Cursor::new(data.to_vec()), dev, expect, &|| false, &mut |_, _, _| {})
    }

    #[test]
    fn a_stream_is_written_and_read_back_as_verified() {
        let dir = scratch("ok");
        let data = pattern(3 * MIB + 1234);
        let mut dev = target(&dir, 8 * MIB as u64);
        let v = run(&data, &mut dev, Some(data.len() as u64)).unwrap();
        assert_eq!(v.bytes, data.len() as u64);
        assert_eq!(v.sha256, hex(&Sha256::digest(&data)));
        let on_disk = std::fs::read(dir.join("device.img")).unwrap();
        assert_eq!(&on_disk[..data.len()], &data[..]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_flipped_byte_in_the_middle_is_caught_by_the_read_back() {
        let dir = scratch("flip-mid");
        let data = pattern(4 * MIB);
        let mut dev = Corrupting { file: target(&dir, 8 * MIB as u64), at: 2 * MIB as u64 + 77 };
        let err = run(&data, &mut dev, None).unwrap_err();
        assert!(matches!(err, WriteError::Mismatch(ref m) if m.contains("contents")), "{err}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_flipped_byte_in_the_first_or_last_megabyte_is_named() {
        let dir = scratch("flip-ends");
        let data = pattern(4 * MIB);
        let mut first = Corrupting { file: target(&dir, 8 * MIB as u64), at: 10 };
        let err = run(&data, &mut first, None).unwrap_err();
        assert!(err.to_string().contains("first megabyte"), "{err}");
        let mut last = Corrupting { file: target(&dir, 8 * MIB as u64), at: data.len() as u64 - 3 };
        let err = run(&data, &mut last, None).unwrap_err();
        assert!(err.to_string().contains("last megabyte"), "{err}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    struct Dies {
        data: Cursor<Vec<u8>>,
        after: usize,
        sent: usize,
    }

    impl Read for Dies {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            if self.sent >= self.after {
                return Err(io::Error::other("connection reset"));
            }
            let n = self.data.read(b)?;
            self.sent += n;
            Ok(n)
        }
    }

    #[test]
    fn an_interrupted_stream_is_an_error_and_never_verified() {
        let dir = scratch("interrupt");
        let mut dev = target(&dir, 8 * MIB as u64);
        let src = Dies { data: Cursor::new(pattern(5 * MIB)), after: 2 * MIB, sent: 0 };
        let err =
            write_and_verify(src, &mut dev, Some(5 * MIB as u64), &|| false, &mut |_, _, _| {})
                .unwrap_err();
        assert!(matches!(err, WriteError::Source(_)), "{err}");
        assert!(err.to_string().contains("not ready"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_short_stream_is_refused_even_when_it_ends_cleanly() {
        let dir = scratch("short");
        let mut dev = target(&dir, 8 * MIB as u64);
        let data = pattern(MIB + 5);
        let err = run(&data, &mut dev, Some(3 * MIB as u64)).unwrap_err();
        assert!(matches!(err, WriteError::Short { got, .. } if got == data.len() as u64), "{err}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn stopping_midway_reports_not_done() {
        let dir = scratch("cancel");
        let mut dev = target(&dir, 8 * MIB as u64);
        let calls = std::cell::Cell::new(0);
        let cancelled = || {
            calls.set(calls.get() + 1);
            calls.get() > 2
        };
        let err = write_and_verify(
            Cursor::new(pattern(5 * MIB)),
            &mut dev,
            None,
            &cancelled,
            &mut |_, _, _| {},
        )
        .unwrap_err();
        assert!(matches!(err, WriteError::Cancelled));
        assert!(err.to_string().contains("will not boot"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
