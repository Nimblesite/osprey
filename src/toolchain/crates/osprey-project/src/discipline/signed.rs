//! A checker that answers an erased module with no `signature` leaves the
//! signing to the compiler ([TYPES-DISCIPLINE-SIGNED]): the erased module is
//! inferred with every file visited before it, exactly as an `hm` module an
//! importer needs, so a checked module may import any module of its project.
//! The checker never runs the compiler on a lone file that cannot resolve its
//! imports.

use super::protocol::Response;
use super::{erase, failure, imports, Discipline};
use crate::{ProjectConfig, ProjectError, SourceFile};

/// `response` with the compiler's signature for its erased module when the
/// checker accepted the module and wrote none; any other answer unchanged.
///
/// # Errors
/// The erased module does not parse, assemble or type-check with the files
/// before it.
pub(super) fn signed(
    config: &ProjectConfig,
    source: &SourceFile,
    visited: &[SourceFile],
    discipline: &Discipline,
    mut response: Response,
) -> Result<Response, ProjectError> {
    let Some(erased) = response
        .erased
        .clone()
        .filter(|_| response.accepted() && response.signature.is_empty())
    else {
        return Ok(response);
    };
    let file = erase::erased_file(source, discipline, erased)?;
    let signature = imports::inferred(config, &file, visited)?;
    let empty = super::facts::blocks(&signature)
        .into_iter()
        .find(|(_, block)| block.lines().skip(1).all(|line| line.trim().is_empty()));
    if let Some((module, _)) = empty {
        return Err(failure(
            &source.path,
            discipline,
            &format!(
                "left its signature to the compiler, but module `{module}` of the erased module exports no function, and a signature cannot spell its values or types yet. Export a function from it, or answer its signature."
            ),
        ));
    }
    response.signature = signature;
    Ok(response)
}
