//! `mediaRender` and `mediaUnrender` in a compiled program [FFI-MEDIA-RENDER]:
//! real child processes, with a fake ffprobe and ffmpeg on the PATH. Every
//! answer, file and argument is worked out from the spec by hand.
use super::built::{build_file, BACKENDS};
use super::{finish, set_mode, temp_dir, Out};
use std::path::{Path, PathBuf};
use std::process::Command;

/// A program for the PATH: its name, its text and its mode.
type Tool = (&'static str, &'static str, u32);

/// Answers with what the audio file holds, so a file is its own duration. Like
/// the real one, it takes a name with a dash first for an option and one with a
/// colon for a protocol, unless `file:` comes before it.
const FFPROBE: &str = r#"#!/bin/sh
for last do :; done
case "$last" in file:*) last=${last#file:} ;; -*|*:*) exit 1 ;; esac
[ -f "$last" ] || exit 1
exec /bin/cat -- "$last"
"#;

/// Notes its arguments in the folder and its process beside it, then runs on
/// until it is stopped, like a render that is far from done. It lets go of the
/// program's error stream, so one left running fails the test and never hangs it.
const FFMPEG: &str = r#"#!/bin/sh
for last do :; done
folder=${last%/*}
echo $$ >> "$TMPDIR/children"
echo piece > "$folder/seg00000.ts"
printf '[%s]' "$@" > "$folder/started.tmp"
echo >> "$folder/started.tmp"
/bin/mv "$folder/started.tmp" "$folder/started"
exec /bin/sleep 60 2>/dev/null
"#;

/// Only runs until it is stopped, which may be before it has done anything.
const FFMPEG_ONLY_RUNS: &str = r#"#!/bin/sh
echo $$ >> "$TMPDIR/children"
exec /bin/sleep 60 2>/dev/null
"#;

/// A folder with the audio files `audio` and the tools `tools`: name, text, mode.
fn stage(name: &str, audio: &[(&str, &str)], tools: &[Tool]) -> PathBuf {
    let dir = temp_dir(name);
    let made = std::fs::create_dir_all(dir.join("bin"));
    assert!(made.is_ok(), "{name}: {made:?}");
    for (file, text) in audio {
        let written = std::fs::write(dir.join(file), text);
        assert!(written.is_ok(), "{file}: {written:?}");
    }
    for (tool, text, mode) in tools {
        let path = dir.join("bin").join(tool);
        let written = std::fs::write(&path, text);
        assert!(written.is_ok(), "{tool}: {written:?}");
        set_mode(&path, *mode);
    }
    dir
}

const TOOLS: &[Tool] = &[("ffprobe", FFPROBE, 0o755), ("ffmpeg", FFMPEG, 0o755)];

/// Runs `program` in `dir` with only its own tools on the PATH.
fn run(program: &Path, dir: &Path, audio: &[&str]) -> Out {
    finish(
        Command::new(program)
            .args(audio)
            .current_dir(dir)
            .env("PATH", dir.join("bin"))
            .env("TMPDIR", dir),
    )
}

/// `text` with the scratch folder and each render's random name taken out.
fn plain(text: &str, dir: &Path) -> String {
    let mut parts = text.split("osprey-cast.");
    let mut plain = parts.next().unwrap_or_default().to_owned();
    plain.extend(parts.flat_map(|part| ["CAST", part.get(6..).unwrap_or("?")]));
    plain.replace(&format!("{}/", dir.display()), "")
}

/// Every child is gone and no render left its folder; how many children ran.
fn assert_nothing_left(dir: &Path, label: &str) -> usize {
    let children = std::fs::read_to_string(dir.join("children")).unwrap_or_default();
    for child in children.lines() {
        let asked = finish(Command::new("/bin/kill").args(["-0", child]));
        assert_ne!(asked.code, Some(0), "{label}: {child} still runs");
    }
    let left = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().contains("osprey-cast"))
        .count();
    assert_eq!(left, 0, "{label}: a render left its folder");
    drop(std::fs::remove_file(dir.join("children")));
    children.lines().count()
}

/// The VOD playlist of `whole` pieces of 4 seconds and the text of a shorter last.
fn playlist(whole: usize, rest: Option<&str>) -> String {
    let mut text = "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:4\n\
                    #EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:VOD\n"
        .to_owned();
    text.extend((0..whole).map(|piece| format!("#EXTINF:4.000000,\nseg{piece:05}.ts\n")));
    text.extend(rest.map(|rest| format!("#EXTINF:{rest},\nseg{whole:05}.ts\n")));
    text + "#EXT-X-ENDLIST\n"
}

/// What the program prints for one render of `audio`: the folder, the playlist,
/// ffmpeg's arguments, the files, and both stops.
fn rendered(audio: &str, playlist: &str) -> String {
    format!(
        "folder CAST\n{playlist}\
         [-nostdin][-loglevel][error][-i][file:{audio}]\
         [-filter_complex][[0:a]showcqt=s=1280x720:fps=30:axis=0:bar_g=2:sono_g=3:count=2,format=yuv420p[v]]\
         [-map][[v]][-map][0:a][-c:v][libx264][-preset][veryfast]\
         [-force_key_frames][expr:gte(t,n_forced*4)][-c:a][aac][-b:a][192k][-ac][2]\
         [-f][hls][-hls_time][4][-hls_playlist_type][vod][-hls_flags][temp_file]\
         [-hls_segment_filename][CAST/seg%05d.ts][CAST/ffmpeg.m3u8]\n\
         CAST/media.m3u8 CAST/seg00000.ts CAST/started\n\
         stopped 0 then error mediaUnrender: CAST: {NOT_RUNNING}, error listDir: CAST: No such file or directory\n"
    )
}

const NOT_RUNNING: &str = "this program has no render running there";

fn refused(audio: &str, reason: &str) -> String {
    format!("error mediaRender: {audio}: {reason}\n")
}

/// The audio files that render: name, duration, whole pieces, last piece.
const RENDERS: &[(&str, &str, usize, Option<&str>)] = &[
    ("song.mp3", "10.25", 2, Some("2.250000")),
    ("日é 🎵.mp3", "4\n", 1, None),
    ("-dash.mp3", "0.5", 0, Some("0.500000")),
    ("Artist: Song.mp3", "8.005", 2, None),
    ("it's \"$(x)\" *.mp3", "3.999999", 0, Some("3.999999")),
    ("longest.mp3", "400000", 100_000, None),
];

const NO_DURATION: &str = "ffprobe reports no duration";
const TOO_LONG: &str = "it is longer than 100000 segments of 4 seconds";
const ABSENT: &str = "No such file or directory";

/// The files that do not: name, what ffprobe says of it, the reason.
const REFUSALS: &[(&str, &str, &str)] = &[
    ("silent.mp3", "", NO_DURATION),
    ("unknown.mp3", "N/A", NO_DURATION),
    ("nan.mp3", "nan", NO_DURATION),
    ("zero.mp3", "0", NO_DURATION),
    ("negative.mp3", "-2", NO_DURATION),
    ("over.mp3", "400000.5", TOO_LONG),
    ("huge.mp3", "1e300", TOO_LONG),
    ("endless.mp3", "inf", TOO_LONG),
];

/// Every audio file in one run of `source`, under every backend.
fn assert_table(file: &str, source: &str) {
    let audio: Vec<_> = RENDERS
        .iter()
        .map(|(name, seconds, ..)| (*name, *seconds))
        .chain(REFUSALS.iter().map(|(name, says, _)| (*name, *says)))
        .collect();
    let dir = stage(&format!("media_{file}"), &audio, TOOLS);
    let mut names: Vec<_> = audio.iter().map(|(name, _)| *name).collect();
    names.extend(["bin", "missing.mp3", ""]);
    let mut expected = String::new();
    for (name, _, whole, rest) in RENDERS {
        expected += &rendered(name, &playlist(*whole, *rest));
    }
    for (name, _, reason) in REFUSALS {
        expected += &refused(name, reason);
    }
    expected += &refused("bin", NO_DURATION);
    expected += &refused("missing.mp3", ABSENT);
    expected += &refused("", ABSENT);
    for backend in BACKENDS {
        let label = format!("{backend} {file}");
        let ran = run(&build_file(&dir, file, source, backend), &dir, &names);
        assert_eq!((ran.code, ran.stderr.as_str()), (Some(0), ""), "{label}");
        let shown = plain(&ran.stdout, &dir);
        let differs = shown.lines().zip(expected.lines()).find(|(a, b)| a != b);
        assert_eq!(differs, None, "{label}: the first line that differs");
        assert!(shown == expected, "{label}: one answer is longer");
        assert_eq!(assert_nothing_left(&dir, &label), RENDERS.len(), "{label}");
    }
}

/// [FFI-MEDIA-RENDER] The folder's exact files, playlist and ffmpeg arguments,
/// or the reason; a stop ends ffmpeg and deletes the folder, once.
#[test]
fn a_render_makes_its_whole_folder_or_says_why_not() {
    assert_table("render.osp", include_str!("../fixtures/media/render.osp"));
}

#[test]
fn a_render_from_ml_answers_the_same() {
    assert_table(
        "render.ospml",
        include_str!("../fixtures/media/render.ospml"),
    );
}

#[test]
fn a_render_from_python_answers_the_same() {
    assert_table("render.py", include_str!("../fixtures/media/render.py"));
}

/// Tools on the PATH, and why no render starts with only those.
const TOOL_CASES: &[(&str, &[Tool], &str)] = &[
    ("none", &[], "ffprobe is not on the PATH"),
    (
        "only_ffmpeg",
        &[("ffmpeg", FFMPEG, 0o755)],
        "ffprobe is not on the PATH",
    ),
    (
        "only_ffprobe",
        &[("ffprobe", FFPROBE, 0o755)],
        "ffmpeg is not on the PATH",
    ),
    (
        "ffprobe_not_a_program",
        &[("ffprobe", FFPROBE, 0o644), ("ffmpeg", FFMPEG, 0o755)],
        "Permission denied",
    ),
    (
        "ffmpeg_not_a_program",
        &[("ffprobe", FFPROBE, 0o755), ("ffmpeg", FFMPEG, 0o644)],
        "Permission denied",
    ),
];

/// [FFI-MEDIA-RENDER] A tool that is missing or cannot run is an `Error` that
/// names it, with no folder and no child left. A missing file is told first.
#[test]
fn a_render_without_its_tools_is_an_error_with_its_reason() {
    for (name, tools, reason) in TOOL_CASES {
        let dir = stage(&format!("media_{name}"), &[("song.mp3", "8")], tools);
        for backend in BACKENDS {
            let label = format!("{backend} {name}");
            let source = include_str!("../fixtures/media/render.osp");
            let program = build_file(&dir, "render.osp", source, backend);
            let ran = run(&program, &dir, &["missing.mp3", "song.mp3"]);
            let expected = refused("missing.mp3", ABSENT) + &refused("song.mp3", reason);
            assert_eq!(
                (ran.code, plain(&ran.stdout, &dir), ran.stderr.as_str()),
                (Some(0), expected, ""),
                "{label}"
            );
            assert_eq!(assert_nothing_left(&dir, &label), 0, "{label}: children");
        }
    }
}

/// What the program prints when it renders 17 times, stops the eighth, renders
/// once more and stops all of them.
fn seventeen_and_one_more() -> String {
    let full = "error mediaRender: 日.mp3: 16 renders are already running";
    let stops: String = (0..17)
        .map(|at| match at {
            7 => format!("error mediaUnrender: CAST: {NOT_RUNNING}\n"),
            16 => format!("error mediaUnrender: {full}: {NOT_RUNNING}\n"),
            _ => "0\n".to_owned(),
        })
        .collect();
    format!("seventeenth: {full}\nfreed 0, a new folder true\nstopped\n{stops}and 0\n")
}

/// [FFI-MEDIA-RENDER] "At most 16 renders run at once": the seventeenth is
/// refused and leaves nothing, and one that is stopped makes room for another.
#[test]
fn a_seventeenth_render_is_refused_until_one_stops() {
    let dir = stage(
        "media_many",
        &[("日.mp3", "8")],
        &[
            ("ffprobe", FFPROBE, 0o755),
            ("ffmpeg", FFMPEG_ONLY_RUNS, 0o755),
        ],
    );
    for backend in BACKENDS {
        let source = include_str!("../fixtures/media/many.osp");
        let program = build_file(&dir, "many.osp", source, backend);
        let ran = run(&program, &dir, &["日.mp3"; 17]);
        assert_eq!(
            (ran.code, plain(&ran.stdout, &dir), ran.stderr.as_str()),
            (Some(0), seventeen_and_one_more(), ""),
            "{backend}"
        );
        let _ = assert_nothing_left(&dir, backend);
    }
}
