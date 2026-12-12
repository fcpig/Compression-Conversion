use super::*;

fn job(path: &Path, output: &Path, target: &str, level: usize) -> Job {
    Job {
        path: path.to_owned(),
        relative: path.file_name().unwrap().into(),
        output: output.to_owned(),
        target: target.into(),
        level,
    }
}

fn small_png() -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut writer = png::Encoder::new(&mut bytes, 4, 4).write_header().unwrap();
    writer.write_image_data(&[42; 16]).unwrap();
    writer.finish().unwrap();
    bytes
}

#[test]
fn png_copy_keeps_original_and_skips_existing_names() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("图.PNG");
    let bytes = small_png();
    fs::write(&input, &bytes).unwrap();
    for level in 0..=3 {
        let result = render(job(&input, dir.path(), "", level)).unwrap();
        assert!(result.kept);
        assert_eq!(
            result.path,
            dir.path().join(format!("图 ({}).PNG", level + 1))
        );
        assert_eq!(fs::read(result.path).unwrap(), bytes);
    }
    assert_eq!(fs::read(input).unwrap(), bytes);
}

#[test]
fn damaged_png_is_never_published() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("bad.png");
    let bytes = small_png();
    let mut corrupt = bytes.clone();
    let idat = bytes.windows(4).position(|b| b == b"IDAT").unwrap();
    corrupt[idat + 4] ^= 1;
    for data in [&bytes[..8], &bytes[..bytes.len() - 4], &corrupt] {
        fs::write(&input, data).unwrap();
        assert!(render(job(&input, dir.path(), "", 2)).is_err());
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn nested_output_stays_under_selected_directory() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("test.png");
    fs::write(&input, small_png()).unwrap();
    for relative in ["../bad.png", "nested/../bad.png", "nested/C:bad.png"] {
        let mut task = job(&input, dir.path(), "", 2);
        task.relative = relative.into();
        assert!(render(task).is_err());
    }
    let mut task = job(&input, dir.path(), "", 2);
    task.relative = "nested/子目录/test.png".into();
    let expected = dir.path().join(&task.relative);
    assert_eq!(render(task).unwrap().path, expected);
}

#[test]
#[ignore = "requires FFmpeg"]
fn remux_requires_video() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("audio.mp4");
    let mut cmd = ffmpeg();
    cmd.args([
        "-v",
        "error",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440",
        "-t",
        "0.1",
        "-c:a",
        "aac",
    ])
    .arg(&input);
    run(cmd).unwrap();
    assert!(render(job(&input, dir.path(), "mkv", 0)).is_err());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
#[ignore = "requires FFmpeg"]
fn remux_keeps_video_and_both_audio_tracks() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("video.mp4");
    let mut create = ffmpeg();
    create
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=32x32",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440",
            "-map",
            "0:v",
            "-map",
            "1:a",
            "-map",
            "1:a",
            "-t",
            "0.3",
            "-c:v",
            "libx264",
            "-c:a",
            "aac",
        ])
        .arg(&input);
    run(create).unwrap();
    let result = render(job(&input, dir.path(), "mkv", 0)).unwrap();
    let mut verify = ffmpeg();
    verify
        .args([
            "-v",
            "error",
            "-xerror",
            "-abort_on",
            "empty_output_stream",
            "-i",
        ])
        .arg(result.path)
        .args([
            "-map", "0:V:0", "-map", "0:a:0", "-map", "0:a:1", "-f", "null", "-",
        ]);
    run(verify).unwrap();
}
