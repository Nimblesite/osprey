//! A checker that answers an erased module with no `signature` leaves the
//! signing to the compiler ([TYPES-DISCIPLINE-SIGNED]): the erased module is
//! inferred with every file visited before it, exactly as an `hm` module an
//! importer needs, so a checked module may import any module of its project.
//! The checker never runs the compiler on a lone file that cannot resolve its
//! imports.

use super::protocol::Response;
use super::{erase, imports, Discipline};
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
    response.signature = imports::inferred(config, &file, visited)?;
    Ok(response)
}
