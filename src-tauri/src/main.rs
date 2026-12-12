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

#[cfg(test)]
#[path = "../../Tests/backend.rs"]
mod tests;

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
                    let mut names = Vec::new();
                    for entry in entries {
                        match entry {
                            Ok(entry) => names.push(entry.file_name()),
                            Err(_) => report.skipped += 1,
                        }
                    }
                    names.sort_unstable();
                    stack.extend(
                        names
                            .into_iter()
                            .rev()
                            .map(|name| (path.join(&name), relative.join(name))),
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
static CPU: Mutex<Option<(sysinfo::System, Instant)>> = Mutex::new(None);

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
    let (system, last) = state.get_or_insert_with(|| {
        let mut system = sysinfo::System::new();
        system.refresh_cpu_usage();
        (system, Instant::now())
    });
    if last.elapsed() >= sysinfo::MINIMUM_CPU_UPDATE_INTERVAL {
        system.refresh_cpu_usage();
        *last = Instant::now();
    }
    system.global_cpu_usage()
}

fn ffmpeg() -> Command {
    let filename = "ffmpeg.exe";
    let adjacent = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|p| p.join(filename)));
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
        let mut child = ffmpeg()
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

fn animated_webp(path: &Path) -> std::io::Result<bool> {
    use std::io::{BufReader, Read, Seek, SeekFrom};
    let mut input = BufReader::new(fs::File::open(path)?);
    let mut header = [0; 30];
    if input.read_exact(&mut header).is_err()
        || &header[..4] != b"RIFF"
        || &header[8..16] != b"WEBPVP8X"
        || header[20] & 2 == 0
    {
        return Ok(false);
    }
    // Validate the container before retaining animations that the decoder cannot open.
    let invalid = || std::io::Error::new(std::io::ErrorKind::InvalidData, "Invalid animated WebP");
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
    if frame {
        Ok(true)
    } else {
        Err(invalid())
    }
}

fn inspect_png(path: &Path, copying: bool) -> Result<bool, String> {
    let input = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(input));
    decoder.ignore_checksums(false);
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let animated = reader.info().animation_control.is_some();
    // FFmpeg decodes animations and conversions. Validate static copies row by row.
    if copying && !animated {
        while reader.next_row().map_err(|e| e.to_string())?.is_some() {
            check_cancelled()?;
        }
        reader.finish().map_err(|e| e.to_string())?;
    }
    Ok(animated)
}

fn check_cancelled() -> Result<(), String> {
    if CANCELLED.load(Ordering::Relaxed) {
        Err("cancelled".into())
    } else {
        Ok(())
    }
}

fn run(mut command: Command) -> Result<(), String> {
    check_cancelled()?;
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

fn output_directory(root: &Path, relative: &Path) -> std::io::Result<PathBuf> {
    let mut directory = root.to_owned();
    let parent = relative.parent().unwrap_or(Path::new(""));
    if parent.as_os_str().is_empty() {
        return Ok(directory);
    }
    // Check each existing junction before creating any descendants through it.
    let base = fs::canonicalize(root)?;
    for component in parent.components() {
        directory.push(component);
        if let Err(error) = fs::create_dir(&directory) {
            if error.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(error);
            }
        }
        if !fs::canonicalize(&directory)?.starts_with(&base) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "Output subfolder is outside the selected folder",
            ));
        }
    }
    Ok(directory)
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
    if !job.path.is_absolute()
        || !job.output.is_absolute()
        || !job.output.is_dir()
        || job.relative.as_os_str().as_encoded_bytes().contains(&b':')
        || job.relative.as_os_str().is_empty()
        || !job
            .relative
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_)))
    {
        return Err("Invalid output folder".into());
    }
    check_cancelled()?;
    let metadata = fs::metadata(&job.path).map_err(|e| e.to_string())?;
    let original = metadata.len();
    if !metadata.is_file() || original == 0 {
        return Err("Input is empty or is not a file".into());
    }
    let same = target == &source;
    let threshold = [0, 24, 12, 4][job.level] * 1024;
    let direct_copy = same
        && (job.level == 0
            || (image && original <= threshold)
            || matches!(source.as_str(), "ico" | "bmp"));
    let animated = match source.as_str() {
        "png" => inspect_png(&job.path, direct_copy)?,
        "webp" => animated_webp(&job.path).map_err(|e| e.to_string())?,
        _ => false,
    };
    if animated && !same {
        return Err("Animated images cannot be converted to a different format".into());
    }
    let mut kept = direct_copy || animated;
    let validated = matches!((source.as_str(), animated), ("png", false) | ("webp", true));
    if kept && !validated {
        let mut validate = ffmpeg();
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
    let directory = output_directory(&job.output, &job.relative).map_err(|e| e.to_string())?;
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
            let mut cmd = ffmpeg();
            cmd.args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-xerror",
                "-abort_on",
                "empty_output",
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
                    if subtitle_codec == "copy" {
                        "0:s?"
                    } else {
                        "0:s"
                    },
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
            if mux_only {
                // Keep all streams and their order, but require a real video packet.
                cmd.args([
                    "-map",
                    "0:V:0",
                    "-c",
                    "copy",
                    "-frames:v",
                    "1",
                    "-f",
                    "null",
                    "-",
                ]);
            }
            cmd
        };
        let encode = || {
            run(args(false, "copy")).or_else(|error| {
                if subtitle_codec == "copy" || error == "cancelled" {
                    Err(error)
                } else {
                    // No subtitles means the retry fails at mapping, before re-encoding.
                    run(args(false, subtitle_codec)).or_else(|_| {
                        check_cancelled()?;
                        Err(error)
                    })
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
        check_cancelled()?;
        let copied = fs::copy(&job.path, &temporary).map_err(|e| e.to_string())?;
        if copied != original {
            return Err("Input size changed during export".into());
        }
    }
    let size = fs::metadata(&temporary).map_err(|e| e.to_string())?.len();
    let stem = job
        .relative
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy();
    let mut temporary = temporary;
    for index in 0..10000 {
        check_cancelled()?;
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
async fn export(app: tauri::AppHandle, job: Job) -> Result<Export, String> {
    let result = tauri::async_runtime::spawn_blocking(move || render(job))
        .await
        .map_err(|e| e.to_string())??;
    if !result.kept && IMAGES.contains(&format(&result.path).as_str()) {
        let _ = app.asset_protocol_scope().allow_file(&result.path);
    }
    Ok(result)
}

#[tauri::command]
async fn clipboard_paths() -> Result<Vec<PathBuf>, String> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    use windows_sys::Win32::{
        System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard},
        UI::Shell::DragQueryFileW,
    };
    const CF_HDROP: u32 = 15;
    struct Clipboard;
    impl Drop for Clipboard {
        fn drop(&mut self) {
            unsafe {
                CloseClipboard();
            }
        }
    }
    // Windows owns the drop handle until the clipboard closes. Copy paths only.
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let _clipboard = Clipboard;
        let drop = GetClipboardData(CF_HDROP);
        if drop.is_null() {
            return Ok(Vec::new());
        }
        let count = DragQueryFileW(drop, u32::MAX, std::ptr::null_mut(), 0);
        let mut paths = Vec::new();
        for index in 0..count {
            let len = DragQueryFileW(drop, index, std::ptr::null_mut(), 0);
            if !(1..=32768).contains(&len) {
                continue;
            }
            let mut buf = vec![0; len as usize + 1];
            if DragQueryFileW(drop, index, buf.as_mut_ptr(), len + 1) == len {
                paths.push(PathBuf::from(OsString::from_wide(&buf[..len as usize])));
            }
        }
        Ok(paths)
    }
}

#[tauri::command]
async fn output_folder(path: PathBuf, reveal: bool) -> Result<bool, String> {
    if !path.is_absolute() || !path.is_dir() {
        return Ok(false);
    }
    if reveal {
        let windows = std::env::var_os("SystemRoot").ok_or("Missing SystemRoot")?;
        Command::new(PathBuf::from(windows).join("explorer.exe"))
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(true)
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            clipboard_paths,
            output_folder,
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
