//! Shows an error to the user, pointing at its place in the code.

use std::io::IsTerminal;

use miette::{LabeledSpan, MietteDiagnostic, NamedSource};

use crate::error::{Error, ErrorKind, line_and_column};

/// Shows an error in a script. `name` says where the code comes from, like the
/// path of the file.
///
/// A person gets the line of code with the mistake underlined. In a log or a
/// pipe it is a single line that is easy to search:
/// `deploy.fresh:3:1: command not found: gti`.
pub fn show_script_error(error: &Error, name: &str, source: &str) {
    if std::io::stderr().is_terminal() {
        let source = NamedSource::new(name, source.to_string());
        eprint!("{:?}", report(error).with_source_code(source));
    } else {
        let (line, column) = line_and_column(source, error.span.start);
        eprintln!("{name}:{line}:{column}: {}", error.kind);
    }
}

/// Shows an error in a line typed at the prompt.
pub fn show_prompt_error(error: &Error, line: &str) {
    // A program that fails has usually explained why. Pointing at it would add
    // noise to everyday things, like a `grep` that finds nothing.
    // An error inside a function belongs to the line where it was written.
    let code = error.source.as_deref().unwrap_or(line);
    let is_failed_program = matches!(error.kind, ErrorKind::CommandFailed { .. });
    if std::io::stderr().is_terminal() && !is_failed_program {
        eprint!("{:?}", report(error).with_source_code(code.to_string()));
    } else {
        eprintln!("fresh: {}", error.kind);
    }
}

/// The error in the form `miette` needs, the crate that draws it. Printing it
/// with `{:?}` gives the drawing.
fn report(error: &Error) -> miette::Report {
    let place = error.span.start..error.span.end;
    let message = error.kind.to_string();
    miette::Report::new(MietteDiagnostic::new(message).with_label(LabeledSpan::underline(place)))
}
