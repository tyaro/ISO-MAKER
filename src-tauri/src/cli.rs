#[cfg(target_os = "windows")]
use std::fs::OpenOptions;
#[cfg(target_os = "windows")]
use std::io::{BufWriter, Read, Write};
#[cfg(target_os = "windows")]
use std::path::PathBuf;
#[cfg(target_os = "windows")]
use std::time::Instant;

#[cfg(target_os = "windows")]
use crate::normalize_drive_letter;
#[cfg(target_os = "windows")]
use crate::winapi::{is_optical_drive_impl, open_optical_device, optical_drive_size_bytes_impl};

#[cfg(target_os = "windows")]
fn print_usage(exe_name: &str) {
    eprintln!("Usage:");
    eprintln!("  {exe_name} <drive_letter> <output_iso> [volume_label]");
    eprintln!("  {exe_name} --cli <drive_letter> <output_iso> [volume_label]");
    eprintln!("  例: {exe_name} D: C:\\Users\\Public\\disc.iso MY_DISC");
}

#[cfg(target_os = "windows")]
fn run_cli_iso_mode(args: &[String]) -> Result<(), String> {
    let source_idx = if args.get(1).map(|s| s.as_str()) == Some("--cli") {
        2usize
    } else {
        1usize
    };

    if args.len() <= source_idx + 1 {
        print_usage(&args[0]);
        return Err("引数が不足しています。".to_string());
    }

    let drive_letter = normalize_drive_letter(args[source_idx].trim())?;
    let output_iso = PathBuf::from(args[source_idx + 1].trim());
    let volume_label = args
        .get(source_idx + 2)
        .map(|s| s.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if !is_optical_drive_impl(&drive_letter) {
        return Err(format!("{drive_letter} は光学ドライブ(CD/DVD)ではありません。"));
    }

    if output_iso.as_os_str().is_empty() {
        return Err("出力先ISOパスを指定してください。".to_string());
    }

    if let Some(parent) = output_iso.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("出力先フォルダ作成に失敗: {e}"))?;
    }

    let mut reader = open_optical_device(&drive_letter)?;
    let writer_file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(&output_iso)
        .map_err(|e| format!("出力ファイルを開けませんでした: {e}"))?;
    let mut writer = BufWriter::new(writer_file);

    let total = optical_drive_size_bytes_impl(&drive_letter);
    let started = Instant::now();
    let mut copied: u64 = 0;
    let mut buffer = vec![0u8; 1024 * 1024];

    loop {
        let read_len = reader
            .read(&mut buffer)
            .map_err(|e| format!("ディスク読取に失敗しました ({} bytes地点): {e}", copied))?;
        if read_len == 0 {
            break;
        }

        writer
            .write_all(&buffer[..read_len])
            .map_err(|e| format!("ISO書込に失敗しました ({} bytes地点): {e}", copied))?;
        copied += read_len as u64;

        if let Some(total_bytes) = total {
            if total_bytes > 0 {
                let p = (copied as f64 / total_bytes as f64) * 100.0;
                eprintln!("[iso-cli] progress: {p:.1}% ({copied}/{total_bytes} bytes)");
            }
        }
    }

    writer
        .flush()
        .map_err(|e| format!("ISO書込のフラッシュに失敗しました: {e}"))?;

    let elapsed_sec = started.elapsed().as_secs_f64();
    let copied_mib = copied as f64 / (1024.0 * 1024.0);
    let speed_mib_s = if elapsed_sec > 0.0 { copied_mib / elapsed_sec } else { 0.0 };

    let label_note = volume_label
        .map(|v| format!("入力ボリュームラベル: {v} (raw copyではメタデータ変更なし)"))
        .unwrap_or_else(|| "入力ボリュームラベル: (未指定)".to_string());

    println!(
        "raw copy 完了\nデバイス: \\.\\{drive}\n出力: {out}\n{label}\nコピー量: {bytes} bytes ({mib:.2} MiB)\n所要時間: {sec:.2} sec\n平均速度: {speed:.2} MiB/s",
        drive = drive_letter,
        out = output_iso.display(),
        label = label_note,
        bytes = copied,
        mib = copied_mib,
        sec = elapsed_sec,
        speed = speed_mib_s
    );

    Ok(())
}

pub fn run_cli_if_requested(args: &[String]) -> Option<i32> {
    if args.len() <= 1 {
        return None;
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = args;
        eprintln!("CUIモードはWindowsでのみサポートします。GUIを起動します。");
        return None;
    }

    #[cfg(target_os = "windows")]
    {
        let first = args.get(1).map(|s| s.as_str()).unwrap_or_default();
        if matches!(first, "-h" | "--help") {
            print_usage(&args[0]);
            return Some(0);
        }

        if first.starts_with('-') && first != "--cli" {
            eprintln!("未対応オプション: {first}");
            print_usage(&args[0]);
            return Some(2);
        }

        match run_cli_iso_mode(args) {
            Ok(()) => Some(0),
            Err(e) => {
                eprintln!("{e}");
                Some(1)
            }
        }
    }
}
