//! The release a runtime archive belongs to. A compiler links only its own:
//! code generated for one runtime crashes or hangs in another.
//! Implements [FFI-LINK-OWN-RUNTIME].

/// The text before the release in `runtime/runtime_version.c`.
const MARK: &[u8] = b"osprey-runtime-version=";

/// The release this compiler was built as. [SWR-VERSION-BUILD-STAMPING]
pub(crate) fn compiler_version() -> &'static str {
    option_env!("OSPREY_VERSION").map_or("0.0.0-dev", |version| version)
}

/// The stamp an archive of this compiler's release carries.
#[cfg(test)]
pub(crate) fn own_stamp() -> String {
    format!("osprey-runtime-version={}\n", compiler_version())
}

/// Read the archive at `path`, refused unless it was built for this compiler.
pub(crate) fn read_own_runtime(path: &str) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("cannot read {path}: {error}"))?;
    match stamped_version(&bytes) {
        Some(version) if version == compiler_version() => Ok(bytes),
        other => Err(foreign(path, other.as_deref())),
    }
}

fn foreign(path: &str, version: Option<&str>) -> String {
    let own = compiler_version();
    let theirs = version.map_or_else(
        || "names no Osprey version".to_owned(),
        |version| format!("is from Osprey {version}"),
    );
    format!(
        "the C runtime {path} {theirs}, but this compiler is Osprey {own}. Reinstall Osprey, \
or in a checkout rebuild the runtime with OSPREY_VERSION={own}"
    )
}

fn stamped_version(archive: &[u8]) -> Option<String> {
    let mut rest = archive;
    while let Some(at) = rest.iter().position(|byte| Some(byte) == MARK.first()) {
        rest = rest.get(at..)?;
        if let Some(tail) = rest.strip_prefix(MARK) {
            let end = tail.iter().position(|byte| *byte == b'\n')?;
            return String::from_utf8(tail.get(..end)?.to_vec()).ok();
        }
        rest = rest.get(1..)?;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{compiler_version, own_stamp, read_own_runtime, stamped_version};

    #[test]
    fn the_stamp_is_found_wherever_the_archive_holds_it() {
        for (archive, version) in [
            (&b"osprey-runtime-version=1.2.3\n"[..], Some("1.2.3")),
            (b"oosprey-runtime-version=0.0.0-dev\n\0o", Some("0.0.0-dev")),
            (b"\0\xffosprey-osprey-runtime-version=9\n", Some("9")),
            (b"", None),
            (b"!<arch>\n", None),
            (b"osprey-runtime-version=1.2.3", None),
            (b"osprey-runtime-version", None),
        ] {
            assert_eq!(stamped_version(archive).as_deref(), version, "{archive:?}");
        }
    }

    #[test]
    fn a_runtime_of_another_release_is_refused_by_name() {
        let path = std::env::temp_dir().join(format!("osprey-stamp-{}.a", std::process::id()));
        let name = path.display().to_string();
        let own = compiler_version();
        let read = |text: &str| {
            std::fs::write(&path, text).expect("archive");
            read_own_runtime(&name)
        };
        assert_eq!(read(&own_stamp()), Ok(own_stamp().into_bytes()));
        let foreign = read("!<arch>\nosprey-runtime-version=0.51.2\n").expect_err("foreign");
        let unnamed = read("!<arch>\n").expect_err("unnamed");
        std::fs::remove_file(&path).expect("cleanup");
        for text in [
            name.as_str(),
            "is from Osprey 0.51.2",
            &format!("Osprey {own}"),
        ] {
            assert!(foreign.contains(text), "{foreign}");
        }
        assert!(unnamed.contains("names no Osprey version"), "{unnamed}");
        assert!(read_own_runtime(&name).expect_err("absent").contains(&name));
    }
}
