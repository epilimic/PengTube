//! Starting programs from inside the title, through PengVIn's programs (mod interface 2.8), which
//! starts them from a helper that began before the title opened the GPU. The title runs without
//! network, and so does what it starts, so a program that needs the network runs through the
//! user's service manager, outside the title, when there is one.

use std::os::fd::BorrowedFd;
use std::sync::LazyLock;

pub use pengvin_mod::session::Started;

/// Whether the user's service manager can run a program outside the title.
static OUTSIDE: LazyLock<bool> = LazyLock::new(|| {
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|dir| dir.join("systemd-run").is_file())
    })
});

/// The words that start `program` with `args`: through the service manager when `outside`.
fn words<'a>(program: &'a str, args: &[&'a str], outside: bool) -> Vec<&'a str> {
    let mut words = Vec::with_capacity(args.len() + 7);
    if outside {
        words.extend([
            "systemd-run",
            "--user",
            "--pipe",
            "--quiet",
            "--collect",
            "--",
        ]);
    }
    words.push(program);
    words.extend_from_slice(args);
    words
}

/// Starts `program` with `args`, outside the title when it needs the network (`outside`) and the
/// service manager can, with `input` as its input and `extra` outputs past its errors.
pub fn run(
    program: &str,
    args: &[&str],
    outside: bool,
    input: Option<BorrowedFd<'_>>,
    extra: usize,
) -> Result<Started, String> {
    let session = crate::session().ok_or("PengTube has not loaded")?;
    let words = words(program, args, outside && *OUTSIDE);
    (session.programs)
        .start(&words, input, extra)
        .map_err(|e| format!("cannot start {program}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_needs_the_network_goes_through_the_service_manager() {
        let manager = [
            "systemd-run",
            "--user",
            "--pipe",
            "--quiet",
            "--collect",
            "--",
        ];
        let cases = [
            ("inside", false, vec!["ffmpeg", "-i", "a b"]),
            (
                "outside",
                true,
                [&manager[..], &["ffmpeg", "-i", "a b"]].concat(),
            ),
        ];
        for (name, outside, want) in cases {
            assert_eq!(words("ffmpeg", &["-i", "a b"], outside), want, "{name}");
        }
    }
}
