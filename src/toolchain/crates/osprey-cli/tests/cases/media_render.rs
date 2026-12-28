//! `mediaRender` in a compiled program answers a `Result` [FFI-MEDIA-RENDER]:
//! every failure is an `Error` with its reason, never an empty folder name. #951
use super::{finish, osprey, temp_dir};
use std::process::Command;

const SOURCE: &str = r#"fn folder(audio) = match mediaRender(audio) {
    Success { value } => "folder ${value}"
    Error { message } => "error ${message}"
}
fn main() = print("${folder("/osprey-no-such.mp3")}\n${folder("song.mp3")}")
"#;

#[test]
fn a_render_that_cannot_start_is_an_error_with_its_reason() {
    let dir = temp_dir("media_render");
    std::fs::write(dir.join("render.osp"), SOURCE).expect("write the program");
    std::fs::write(dir.join("song.mp3"), "audio").expect("write the audio");
    for backend in ["gc", "arc", "ownership"] {
        let program = dir.join(format!("render-{backend}"));
        let built = finish(
            osprey()
                .arg(dir.join("render.osp"))
                .args(["--compile", "--quiet", &format!("--memory={backend}"), "-o"])
                .arg(&program),
        );
        assert_eq!(built.code, Some(0), "{backend}: {}", built.stderr);
        // Nothing on this PATH: no ffprobe, so the render stops before it starts.
        let ran = finish(
            Command::new(&program)
                .current_dir(&dir)
                .env("PATH", dir.join("empty"))
                .env("TMPDIR", &dir),
        );
        assert_eq!(
            (ran.code, ran.stdout.as_str()),
            (
                Some(0),
                "error mediaRender: /osprey-no-such.mp3: No such file or directory\n\
                 error mediaRender: song.mp3: ffprobe is not on the PATH\n"
            ),
            "{backend}: {}",
            ran.stderr
        );
        let left = std::fs::read_dir(&dir)
            .expect("read the scratch folder")
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().contains("osprey-cast"))
            .count();
        assert_eq!(left, 0, "{backend}: a failed render left its folder");
    }
}
