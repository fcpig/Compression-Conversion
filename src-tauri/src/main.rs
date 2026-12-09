#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::Manager;

const IMAGES: &[&str] = &["jpg", "png", "webp", "bmp", "ico"];
const VIDEOS: &[&str] = &["mp4", "mov", "mkv", "webm", "avi"];
const LIMIT: usize = 500;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    path: PathBuf,
    relative: PathBuf,
    kind: &'static str,
    size: u64,
    format: String,
}

#[derive(Serialize)]
struct Scan {
    items: Vec<Item>,
    limited: bool,
    skipped: usize,
}

fn format(path: &Path) -> String {
    match path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
        .as_str()
    {
        "jpeg" => "jpg".into(),
        other => other.into(),
    }
}

#[tauri::command]
async fn scan(
    app: tauri::AppHandle,
    paths: Vec<PathBuf>,
    existing: Vec<PathBuf>,
) -> Result<Scan, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut seen: HashSet<_> = existing
            .into_iter()
            .map(|path| fs::canonicalize(&path).unwrap_or(path))
            .collect();
        let mut report = Scan {
            items: vec![],
            limited: false,
            skipped: 0,
        };
        let mut stack: Vec<_> = paths
            .into_iter()
            .rev()
            .map(|p| {
                let relative = PathBuf::from(p.file_name().unwrap_or_default());
                (p, relative)
            })
            .collect();
        while let Some((path, relative)) = stack.pop() {
            let Ok(meta) = fs::symlink_metadata(&path) else {
                report.skipped += 1;
                continue;
            };
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if meta.file_attributes() & 0x400 != 0 {
                    report.skipped += 1;
                    continue;
                }
            }
            if meta.is_dir() {
                if let Ok(entries) = fs::read_dir(&path) {
                    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
                    entries.sort_by_key(|entry| entry.file_name());
                    stack.extend(
                        entries
                            .into_iter()
                            .rev()
                            .map(|entry| (entry.path(), relative.join(entry.file_name()))),
                    );
                } else {
                    report.skipped += 1;
                }
                continue;
            }
            let format = format(&path);
            let kind = if IMAGES.contains(&format.as_str()) {
                "image"
            } else if VIDEOS.contains(&format.as_str()) {
                "video"
            } else {
                report.skipped += 1;
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let identity = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if seen.contains(&identity) {
                continue;
            }
            if seen.len() >= LIMIT {
                report.limited = true;
                break;
            }
            seen.insert(identity);
            let _ = app.asset_protocol_scope().allow_file(&path);
            report.items.push(Item {
                path,
                relative,
                kind,
                size: meta.len(),
                format,
            });
        }
        report
    })
    .await
    .map_err(|error| error.to_string())
}

static CANCELLED: AtomicBool = AtomicBool::new(false);
static CPU: Mutex<Option<sysinfo::System>> = Mutex::new(None);

#[tauri::command]
fn begin() {
    CANCELLED.store(false, Ordering::Relaxed);
}

#[tauri::command]
fn cancel() {
    CANCELLED.store(true, Ordering::Relaxed);
}

#[tauri::command]
fn cpu_load() -> f32 {
    let mut state = CPU.lock().unwrap();
    let system = state.get_or_insert_with(sysinfo::System::new);
    system.refresh_cpu_usage();
    system.global_cpu_usage()
}

fn engine(name: &str) -> Command {
    let filename = format!("{name}.exe");
    let adjacent = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|p| p.join(&filename)));
    let mut command = Command::new(
        adjacent
            .filter(|path| path.is_file())
            .unwrap_or_else(|| PathBuf::from(filename)),
    );
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_4000);
    }
    command
}

fn input_demux(format: &str) -> &'static str {
    match format {
        "jpg" => "jpeg_pipe",
        "png" => "png_pipe",
        "webp" => "webp_pipe",
        "bmp" => "bmp_pipe",
        "ico" => "ico",
        "mp4" | "mov" => "mov",
        "mkv" | "webm" => "matroska",
        "avi" => "avi",
        _ => unreachable!(),
    }
}

#[tauri::command]
async fn video_preview(
    app: tauri::AppHandle,
    path: PathBuf,
) -> Result<tauri::ipc::Response, String> {
    let source = format(&path);
    if !path.is_absolute()
        || !VIDEOS.contains(&source.as_str())
        || !app.asset_protocol_scope().is_allowed(&path)
    {
        return Err("Video is outside the imported files".into());
    }

    tauri::async_runtime::spawn_blocking(move || {
        let frame = tempfile::NamedTempFile::new().map_err(|error| error.to_string())?;
        let mut child = engine("ffmpeg")
            .args([
                "-v",
                "error",
                "-nostdin",
                "-y",
                "-protocol_whitelist",
                "file",
                "-threads",
                "1",
            ])
            .args(["-f", input_demux(&source), "-i"])
            .arg(path)
            .args([
                "-map",
                "0:V:0",
                "-frames:v",
                "1",
                "-filter_threads",
                "1",
                "-vf",
                "scale=w='min(960,iw)':h='min(600,ih)':force_original_aspect_ratio=decrease",
                "-threads",
                "1",
                "-c:v",
                "mjpeg",
                "-q:v",
                "4",
                "-f",
                "image2",
                "-update",
                "1",
            ])
            .arg(frame.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| error.to_string())?;

        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => break,
                Ok(Some(_)) => return Err("Unable to decode a preview frame".into()),
                Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(25)),
                result => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(result.err().map_or_else(
                        || "Video preview timed out".into(),
                        |error| error.to_string(),
                    ));
                }
            }
        }
        let bytes = fs::read(frame.path()).map_err(|error| error.to_string())?;
        if bytes.is_empty() {
            return Err("Video has no preview frame".into());
        }
        Ok(tauri::ipc::Response::new(bytes))
    })
    .await
    .map_err(|error| error.to_string())?
}

fn animated_image(path: &Path, format: &str) -> std::io::Result<bool> {
    use std::io::{BufReader, Read, Seek, SeekFrom};
    let mut input = BufReader::new(fs::File::open(path)?);
    if format == "webp" {
        let mut header = [0; 30];
        if input.read_exact(&mut header).is_err()
            || &header[..4] != b"RIFF"
            || &header[8..16] != b"WEBPVP8X"
            || header[20] & 2 == 0
        {
            return Ok(false);
        }
        // Validate the container before retaining animations that the decoder cannot open.
        let invalid =
            || std::io::Error::new(std::io::ErrorKind::InvalidData, "Invalid animated WebP");
        let end = u64::from(u32::from_le_bytes(header[4..8].try_into().unwrap())) + 8;
        if end != input.get_ref().metadata()?.len() || &header[16..20] != b"\x0a\0\0\0" {
            return Err(invalid());
        }
        let mut animation = false;
        let mut frame = false;
        let mut offset = 30;
        while offset < end {
            let mut chunk = [0; 8];
            input.read_exact(&mut chunk)?;
            let size = u64::from(u32::from_le_bytes(chunk[4..].try_into().unwrap()));
            let padded = size + (size % 2);
            offset += 8 + padded;
            if offset > end {
                return Err(invalid());
            }
            animation |= &chunk[..4] == b"ANIM" && size == 6;
            frame |= &chunk[..4] == b"ANMF" && animation && size >= 24;
            input.seek(SeekFrom::Start(offset))?;
        }
        return if frame { Ok(true) } else { Err(invalid()) };
    }
    input.seek(SeekFrom::Start(8))?;
    let mut chunk = [0; 8];
    while input.read_exact(&mut chunk).is_ok() {
        match &chunk[4..] {
            b"acTL" => return Ok(true),
            b"IDAT" | b"IEND" => break,
            _ => {
                let size = u32::from_be_bytes(chunk[..4].try_into().unwrap());
                input.seek(SeekFrom::Current(i64::from(size) + 4))?;
            }
        }
    }
    Ok(false)
}

fn run(mut command: Command) -> Result<(), String> {
    if CANCELLED.load(Ordering::Relaxed) {
        return Err("cancelled".into());
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("FFmpeg: {error}"))?;
    let mut stderr = child.stderr.take().unwrap();
    let reader = thread::spawn(move || {
        use std::io::{Read, Write};
        let mut bytes = Vec::new();
        let _ = (&mut stderr).take(8192).read_to_end(&mut bytes);
        let _ = std::io::copy(&mut stderr, &mut std::io::sink().by_ref());
        String::from_utf8_lossy(&bytes).trim().to_owned()
    });
    loop {
        if CANCELLED.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("cancelled".into());
        }
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            let details = reader.join().unwrap_or_default();
            return if status.success() {
                Ok(())
            } else {
                Err(if details.is_empty() {
                    status.to_string()
                } else {
                    details
                })
            };
        }
        thread::sleep(Duration::from_millis(20));
    }
}

#[derive(Deserialize)]
struct Job {
    path: PathBuf,
    relative: PathBuf,
    output: PathBuf,
    target: String,
    level: usize,
}

#[derive(Serialize)]
struct Export {
    path: PathBuf,
    size: u64,
    kept: bool,
}

fn render(job: Job) -> Result<Export, String> {
    let source = format(&job.path);
    let image = IMAGES.contains(&source.as_str());
    let accepted = if image { IMAGES } else { VIDEOS };
    let target = if job.target.is_empty() {
        &source
    } else {
        &job.target
    };
    if !accepted.contains(&source.as_str()) || !accepted.contains(&target.as_str()) || job.level > 3
    {
        return Err("Unsupported format or compression level".into());
    }
    if !job.output.is_dir()
        || job.relative.as_os_str().is_empty()
        || !job
            .relative
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_)))
    {
        return Err("Invalid output folder".into());
    }
    if CANCELLED.load(Ordering::Relaxed) {
        return Err("cancelled".into());
    }
    let metadata = fs::metadata(&job.path).map_err(|e| e.to_string())?;
    let original = metadata.len();
    if !metadata.is_file() || original == 0 {
        return Err("Input is empty or is not a file".into());
    }
    let same = target == &source;
    let animated = matches!(source.as_str(), "webp" | "png")
        && animated_image(&job.path, &source).map_err(|e| e.to_string())?;
    if animated && !same {
        return Err("Animated images cannot be converted to a different format".into());
    }
    let threshold = [0, 24, 12, 4][job.level] * 1024;
    let direct_copy = same
        && (job.level == 0
            || (image && original <= threshold)
            || animated
            || matches!(source.as_str(), "ico" | "bmp"));
    if direct_copy && !(animated && source == "webp") {
        let mut validate = engine("ffmpeg");
        validate
            .args([
                "-v",
                "error",
                "-xerror",
                "-abort_on",
                "empty_output",
                "-nostdin",
                "-protocol_whitelist",
                "file",
                "-threads",
                "1",
                "-f",
                if animated {
                    "apng"
                } else {
                    input_demux(&source)
                },
                "-i",
            ])
            .arg(&job.path)
            .args(["-map", "0:V:0", "-frames:v", "1", "-f", "null", "-"]);
        run(validate)?;
    }
    let mut kept = direct_copy;
    let directory = job
        .output
        .join(job.relative.parent().unwrap_or(Path::new("")));
    fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let extension = if same {
        job.path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    } else {
        target.clone()
    };
    let temporary = tempfile::Builder::new()
        .prefix(".batch-")
        .suffix(&format!(".{extension}"))
        .tempfile_in(&directory)
        .map_err(|e| e.to_string())?
        .into_temp_path();

    if !kept {
        let cores = thread::available_parallelism().map_or(2, |value| value.get());
        let load = cpu_load();
        let threads = if load > 70.0 {
            1
        } else if image {
            (cores / 4).clamp(1, 2)
        } else {
            (cores / 2).clamp(1, 6)
        };
        let threads = threads.to_string();
        let subtitle_codec = match target.as_str() {
            "mp4" | "mov" => "mov_text",
            "webm" => "webvtt",
            _ => "copy",
        };
        let args = |mux_only: bool, subtitle_codec: &str| {
            let mut cmd = engine("ffmpeg");
            cmd.args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-xerror",
                "-nostdin",
                "-y",
                "-protocol_whitelist",
                "file",
                "-threads",
                &threads,
                "-filter_threads",
                &threads,
                "-f",
                input_demux(&source),
                "-i",
            ])
            .arg(&job.path);
            if mux_only {
                cmd.args(["-map", "0", "-c", "copy", "-c:s", subtitle_codec]);
            } else if image {
                cmd.args(["-map", "0:v:0", "-frames:v", "1", "-threads", &threads]);
                match target.as_str() {
                    "jpg" => {
                        cmd.args(["-c:v", "mjpeg", "-q:v", ["1", "2", "4", "7"][job.level]]);
                    }
                    "webp" => {
                        cmd.args([
                            "-c:v",
                            "libwebp",
                            "-lossless",
                            if job.level == 0 { "1" } else { "0" },
                            "-quality",
                            ["100", "91", "79", "62"][job.level],
                        ]);
                    }
                    "png" => {
                        cmd.args(["-c:v", "png", "-compression_level", "9", "-pred", "mixed"]);
                    }
                    "bmp" => {
                        cmd.args(["-c:v", "bmp", "-pix_fmt", "bgra"]);
                    }
                    "ico" => {
                        cmd.args(["-vf", "scale=w='min(256,iw)':h='min(256,ih)':force_original_aspect_ratio=decrease",
                        "-c:v", "png", "-pix_fmt", "rgba", "-compression_level", "9", "-f", "ico"]);
                    }
                    _ => unreachable!(),
                }
                if target != "ico" {
                    cmd.args(["-f", "image2", "-update", "1"]);
                }
            } else {
                cmd.args([
                    "-map",
                    "0:V",
                    "-map",
                    "0:a?",
                    "-map",
                    "0:s?",
                    "-c:s",
                    subtitle_codec,
                    "-threads",
                    &threads,
                ]);
                if target == "webm" {
                    cmd.args([
                        "-c:v",
                        "libvpx-vp9",
                        "-crf",
                        ["12", "23", "30", "38"][job.level],
                        "-b:v",
                        "0",
                        "-deadline",
                        "good",
                        "-cpu-used",
                        "3",
                        "-row-mt",
                        "1",
                        "-c:a",
                        "libopus",
                        "-b:a",
                        ["192k", "160k", "128k", "96k"][job.level],
                    ]);
                } else {
                    cmd.args([
                        "-c:v",
                        "libx264",
                        "-preset",
                        "medium",
                        "-crf",
                        ["12", "19", "23", "28"][job.level],
                        "-vf",
                        "pad=ceil(iw/2)*2:ceil(ih/2)*2",
                        "-pix_fmt",
                        "yuv420p",
                    ]);
                    let audio = match target.as_str() {
                        "avi" => "libmp3lame",
                        "mkv" if same => "copy",
                        _ => "aac",
                    };
                    cmd.args(["-c:a", audio]);
                    if audio != "copy" {
                        cmd.args(["-b:a", ["192k", "160k", "128k", "96k"][job.level]]);
                    }
                }
            }
            if matches!(target.as_str(), "mp4" | "mov") {
                cmd.args(["-movflags", "+faststart"]);
            }
            cmd.arg(&temporary);
            cmd
        };
        let encode = || {
            run(args(false, "copy")).or_else(|error| {
                if subtitle_codec == "copy" || error == "cancelled" {
                    Err(error)
                } else {
                    run(args(false, subtitle_codec))
                }
            })
        };
        let remuxed = !image
            && job.level == 0
            && (run(args(true, "copy")).is_ok()
                || (subtitle_codec != "copy" && run(args(true, subtitle_codec)).is_ok()));
        if !remuxed {
            encode()?;
        }
        let candidate = fs::metadata(&temporary).map_err(|e| e.to_string())?.len();
        if candidate == 0 {
            return Err("Empty output".into());
        }
        kept = same && candidate >= original.saturating_sub((original / 100).max(1));
    }
    if kept {
        fs::copy(&job.path, &temporary).map_err(|e| e.to_string())?;
    }
    let size = fs::metadata(&temporary).map_err(|e| e.to_string())?.len();
    if CANCELLED.load(Ordering::Relaxed) {
        return Err("cancelled".into());
    }
    let stem = job
        .relative
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy();
    let mut temporary = temporary;
    for index in 0..10000 {
        let suffix = if index == 0 {
            String::new()
        } else {
            format!(" ({index})")
        };
        let path = directory.join(format!("{stem}{suffix}.{extension}"));
        match temporary.persist_noclobber(&path) {
            Ok(()) => return Ok(Export { path, size, kept }),
            Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
                temporary = error.path
            }
            Err(error) => return Err(error.error.to_string()),
        }
    }
    Err("Too many files with the same name".into())
}

#[tauri::command]
async fn export(job: Job) -> Result<Export, String> {
    tauri::async_runtime::spawn_blocking(move || render(job))
        .await
        .map_err(|e| e.to_string())?
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            scan,
            begin,
            cancel,
            cpu_load,
            export,
            video_preview
        ])
        .run(tauri::generate_context!())
        .expect("desktop application failed");
}
