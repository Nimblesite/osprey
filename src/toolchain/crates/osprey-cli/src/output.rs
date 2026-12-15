//! The command line's one way to standard output (#585). `print!` panics when a
//! write fails, so `osprey f.osp --llvm | head` crashed the compiler
//! ([FAILURE-EXPLICIT]). A reader that closes early has what it wanted, and the
//! command keeps its own verdict; any other failed write fails the command.

use std::fmt::Arguments;
use std::io::{ErrorKind, Write};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};

/// Whether output was lost to anything but a reader that closed early.
static LOST: AtomicBool = AtomicBool::new(false);

/// Write `text` to standard output.
pub(crate) fn write(text: Arguments<'_>) {
    let mut out = std::io::stdout().lock();
    if let Err(error) = out.write_fmt(text).and_then(|()| out.flush()) {
        let reported = error.kind() == ErrorKind::BrokenPipe || LOST.swap(true, Ordering::Relaxed);
        if !reported {
            eprintln!("osprey: cannot write to standard output: {error}");
        }
    }
}

/// The exit status of a command that answered `code`, once its output is out.
pub(crate) fn verdict(code: ExitCode) -> ExitCode {
    if LOST.load(Ordering::Relaxed) {
        ExitCode::FAILURE
    } else {
        code
    }
}

/// `print!`, without the panic.
macro_rules! out {
    ($($text:tt)*) => { $crate::output::write(format_args!($($text)*)) };
}

/// `println!`, without the panic.
macro_rules! outln {
    ($($text:tt)*) => { $crate::output::write(format_args!("{}\n", format_args!($($text)*))) };
}
