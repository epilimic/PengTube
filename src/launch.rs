//! Starting programs from inside the title. Two things stand in the way of starting them directly:
//! the title runs without network, and so does what it starts; and once the title has the GPU
//! open, a program started from it hangs on its way in, until the GPU's queue empties, because the
//! copy of the GPU's file it is handed is flushed as it closes. So a shell started while PengTube
//! loads, before the GPU is open, starts every program, and the user's service manager runs them
//! outside the title when there is one, with network. Their output comes back through named pipes.

use std::fs::File;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

/// The shell that starts programs, and where their pipes go.
pub struct Launcher {
    shell: Mutex<ChildStdin>,
    dir: PathBuf,
    /// Whether programs run through the user's service manager.
    outside: bool,
    next: AtomicU64,
}

static LAUNCHER: OnceLock<Launcher> = OnceLock::new();

/// Starts the shell; to be called while PengTube loads, before the title opens the GPU.
pub fn start() -> Result<(), String> {
    let outside = std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|dir| dir.join("systemd-run").is_file())
    });
    let dir = std::env::temp_dir().join(format!("pengtube-{}", std::process::id()));
    let launcher = Launcher::start(dir, outside)?;
    let _ = LAUNCHER.set(launcher);
    Ok(())
}

/// Starts `program` with `args`: what it writes, and what it writes about itself.
pub fn run(program: &str, args: &[&str]) -> Result<(File, File), String> {
    LAUNCHER
        .get()
        .ok_or("PengTube could not start programs when it loaded")?
        .run(program, args)
}

impl Launcher {
    pub fn start(dir: PathBuf, outside: bool) -> Result<Launcher, String> {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
        let mut shell = Command::new("sh")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot start sh: {e}"))?;
        let stdin = shell.stdin.take().ok_or("sh took no commands")?;
        Ok(Launcher {
            shell: Mutex::new(stdin),
            dir,
            outside,
            next: AtomicU64::new(0),
        })
    }

    /// Starts `program` with `args`: what it writes, and what it writes about itself. Reading both
    /// to their end waits for it to finish; dropping them ends it the next time it writes.
    pub fn run(&self, program: &str, args: &[&str]) -> Result<(File, File), String> {
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        let out = self.dir.join(format!("out-{n}"));
        let err = self.dir.join(format!("err-{n}"));
        fifo(&out)?;
        fifo(&err)?;
        let mut line = String::new();
        if self.outside {
            line.push_str("systemd-run --user --pipe --quiet --collect -- ");
        }
        line.push_str(&quote(program));
        for arg in args {
            line.push(' ');
            line.push_str(&quote(arg));
        }
        line.push_str(&format!(
            " </dev/null >{} 2>{} &\n",
            quote(&out.to_string_lossy()),
            quote(&err.to_string_lossy())
        ));
        self.shell
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .write_all(line.as_bytes())
            .map_err(|e| format!("the shell that starts programs has gone ({e})"))?;
        // The shell opens them in this order as it starts the program.
        let opened = File::open(&out).and_then(|out| Ok((out, File::open(&err)?)));
        let _ = std::fs::remove_file(&out);
        let _ = std::fs::remove_file(&err);
        opened.map_err(|e| format!("cannot read what {program} writes: {e}"))
    }
}

unsafe extern "C" {
    fn mkfifo(path: *const std::ffi::c_char, mode: u32) -> i32;
}

/// Makes a named pipe at `path`.
fn fifo(path: &Path) -> Result<(), String> {
    let mut bytes = path.as_os_str().as_bytes().to_vec();
    bytes.push(0);
    // SAFETY: a nul-terminated path that outlives the call.
    if unsafe { mkfifo(bytes.as_ptr().cast(), 0o600) } != 0 {
        let e = std::io::Error::last_os_error();
        return Err(format!("cannot make {}: {e}", path.display()));
    }
    Ok(())
}

/// `text` as one word for the shell.
fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn read(mut from: File) -> String {
        let mut text = String::new();
        from.read_to_string(&mut text).unwrap();
        text
    }

    #[test]
    fn a_program_gets_its_words_as_given_and_its_output_comes_back() {
        let dir = std::env::temp_dir().join(format!("pengtube-test-{}", std::process::id()));
        let launcher = Launcher::start(dir.clone(), false).unwrap();
        let cases = [
            ("plain", "a"),
            ("spaces", "two words"),
            ("quotes", "it's \"so\""),
            ("shell", "$HOME `x` ; & > *"),
        ];
        for (name, word) in cases {
            let (out, err) = launcher
                .run("sh", &["-c", "printf %s \"$1\"; printf e >&2", "sh", word])
                .unwrap();
            assert_eq!(read(out), word, "{name}");
            assert_eq!(read(err), "e", "{name}: what it says about itself");
        }
        let (out, err) = launcher.run("no-such-program-pengtube", &[]).unwrap();
        assert_eq!(read(out), "", "a missing program writes nothing");
        assert!(!read(err).is_empty(), "the shell says why");
        assert_eq!(
            std::fs::read_dir(&dir).unwrap().count(),
            0,
            "no pipes are left behind"
        );
        let _ = std::fs::remove_dir(&dir);
    }
}
