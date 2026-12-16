//! Starting programs from inside the title, through PengVIn's programs (mod interface 2.8), which
//! starts them from a helper that began before the title opened the GPU. They are cut off from
//! the network, as the title is, unless they ask for it.

use std::os::fd::BorrowedFd;

pub use pengvin_mod::programs::Started;

/// Starts `program` with `args`, with the network if `network`, `input` as its input, and
/// `extra` outputs past its errors.
pub fn run(
    program: &str,
    args: &[&str],
    network: bool,
    input: Option<BorrowedFd<'_>>,
    extra: usize,
) -> Result<Started, String> {
    let session = crate::session().ok_or("PengTube has not loaded")?;
    let words = [&[program], args].concat();
    session
        .programs()
        .start(&words, input, extra, network)
        .map_err(|e| format!("cannot start {program}: {e}"))
}
