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

/// One program of a pipeline, and whether it needs the network the title does not have.
pub struct Stage<'a> {
    pub program: &'a str,
    pub args: &'a [&'a str],
    pub outside: bool,
}

/// What a pipeline writes: the last program's output, what they all write about themselves, and
/// the extra outputs, which the programs write to as descriptors 3 and on.
pub struct Opened {
    pub out: File,
    pub err: File,
    pub extra: Vec<File>,
}

/// Starts `stages`, each writing into the next, with `extra` more outputs.
pub fn run(stages: &[Stage], extra: usize) -> Result<Opened, String> {
    LAUNCHER
        .get()
        .ok_or("PengTube could not start programs when it loaded")?
        .run(stages, extra)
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

    /// Starts `stages`, each writing into the next, with `extra` more outputs. Reading what they
    /// write to its end waits for them to finish; dropping it ends them the next time they write.
    pub fn run(&self, stages: &[Stage], extra: usize) -> Result<Opened, String> {
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        // In the order the shell opens them as it starts the pipeline.
        let pipes: Vec<PathBuf> = (0..2 + extra)
            .map(|i| self.dir.join(format!("{n}-{i}")))
            .collect();
        let made = pipes.iter().try_for_each(|pipe| fifo(pipe));
        if let Err(e) = made {
            pipes
                .iter()
                .for_each(|pipe| drop(std::fs::remove_file(pipe)));
            return Err(e);
        }
        let mut line = String::from("{ ");
        for (i, stage) in stages.iter().enumerate() {
            if i > 0 {
                line.push_str(" | ");
            }
            if stage.outside && self.outside {
                line.push_str("systemd-run --user --pipe --quiet --collect -- ");
            }
            line.push_str(&quote(stage.program));
            for arg in stage.args {
                line.push(' ');
                line.push_str(&quote(arg));
            }
        }
        line.push_str("; } </dev/null");
        for (fd, pipe) in pipes.iter().enumerate() {
            line.push_str(&format!(" {}>{}", fd + 1, quote(&pipe.to_string_lossy())));
        }
        line.push_str(" &\n");
        let written = self
            .shell
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .write_all(line.as_bytes());
        let opened = written
            .map_err(|e| format!("the shell that starts programs has gone ({e})"))
            .and_then(|()| {
                pipes
                    .iter()
                    .map(|pipe| File::open(pipe).map_err(|e| format!("cannot read a pipe: {e}")))
                    .collect::<Result<Vec<_>, _>>()
            });
        pipes
            .iter()
            .for_each(|pipe| drop(std::fs::remove_file(pipe)));
        let mut opened = opened?.into_iter();
        let (Some(out), Some(err)) = (opened.next(), opened.next()) else {
            return Err("no pipes".into());
        };
        Ok(Opened {
            out,
            err,
            extra: opened.collect(),
        })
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
    fn programs_get_their_words_as_given_and_their_output_comes_back() {
        let dir = std::env::temp_dir().join(format!("pengtube-test-{}", std::process::id()));
        let launcher = Launcher::start(dir.clone(), false).unwrap();
        let run = |stages: &[Stage], extra| launcher.run(stages, extra).unwrap();
        let cases = [
            ("plain", "a"),
            ("spaces", "two words"),
            ("quotes", "it's \"so\""),
            ("shell", "$HOME `x` ; & > * }"),
        ];
        for (name, word) in cases {
            let args = [
                "-c",
                "printf %s \"$1\"; printf e >&2; printf x >&3",
                "sh",
                word,
            ];
            let stage = Stage {
                program: "sh",
                args: &args,
                outside: false,
            };
            let Opened { out, err, extra } = run(&[stage], 1);
            assert_eq!(read(out), word, "{name}");
            assert_eq!(read(err), "e", "{name}: what it says about itself");
            let extra: Vec<String> = extra.into_iter().map(read).collect();
            assert_eq!(extra, ["x"], "{name}: the extra output");
        }
        let first = ["-c", "printf ab"];
        let second = ["-c", "cat; printf c"];
        let pipeline = [
            Stage {
                program: "sh",
                args: &first,
                outside: false,
            },
            Stage {
                program: "sh",
                args: &second,
                outside: false,
            },
        ];
        assert_eq!(
            read(run(&pipeline, 0).out),
            "abc",
            "each writes into the next"
        );
        let missing = Stage {
            program: "no-such-program-pengtube",
            args: &[],
            outside: false,
        };
        let Opened { out, err, .. } = run(&[missing], 0);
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
