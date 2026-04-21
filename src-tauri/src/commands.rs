use std::sync::atomic::Ordering;

use crate::types::*;
use crate::{emit_progress, normalize_drive_letter, operation_cancel_flag};

#[cfg(target_os = "windows")]
use crate::winapi::{
    get_volume_label_impl, is_optical_drive_impl, list_optical_drives_impl, open_optical_device,
    optical_drive_size_bytes_impl,
};
#[cfg(target_os = "windows")]
use std::{
    fs,
    io::{BufWriter, Read, Seek, SeekFrom, Write},
    path::PathBuf,
    time::Instant,
};

/// ISO 9660 Primary Volume Descriptor のボリューム識別子フィールドを上書きする。
/// セクタ16（バイトオフセット 32768）の先頭から 40 バイト目が
/// 32 バイトの Volume Identifier（大文字・スペース埋め）。
/// "CD001" シグネチャが見つからない場合（UDF のみ等）は何もしない。
#[cfg(target_os = "windows")]
fn patch_iso_volume_label(iso_path: &PathBuf, label: &str) -> Result<(), String> {
    const PVD_OFFSET: u64 = 16 * 2048;
    const VOL_ID_OFFSET: u64 = PVD_OFFSET + 40;
    const VOL_ID_LEN: usize = 32;

    let mut file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(iso_path)
        .map_err(|e| format!("ISO パッチ用オープン失敗: {e}"))?;

    // 'CD001' シグネチャを確認（PVD+1 バイト目）
    file.seek(SeekFrom::Start(PVD_OFFSET + 1))
        .map_err(|e| format!("PVD シーク失敗: {e}"))?;
    let mut sig = [0u8; 5];
    file.read_exact(&mut sig)
        .map_err(|e| format!("PVD シグネチャ読み取り失敗: {e}"))?;
    if &sig != b"CD001" {
        // ISO 9660 PVD なし（UDF 専用等）—パッチをスキップ
        return Ok(());
    }

    // ラベルを大文字化・最大 32 バイトに切り詰め・スペース埋め
    let upper = label.to_uppercase();
    let truncated = &upper[..upper.len().min(VOL_ID_LEN)];
    let mut buf = [0x20u8; VOL_ID_LEN];
    buf[..truncated.len()].copy_from_slice(truncated.as_bytes());

    file.seek(SeekFrom::Start(VOL_ID_OFFSET))
        .map_err(|e| format!("ボリューム ID シーク失敗: {e}"))?;
    file.write_all(&buf)
        .map_err(|e| format!("ボリュームラベル書き込み失敗: {e}"))?;

    Ok(())
}

#[tauri::command]
pub(crate) async fn get_drive_volume_label(
    drive_letter: String,
) -> Result<Option<String>, String> {
    #[cfg(target_os = "windows")]
    {
        tauri::async_runtime::spawn_blocking(move || {
            let dl = normalize_drive_letter(&drive_letter)?;
            Ok(get_volume_label_impl(&dl))
        })
        .await
        .map_err(|e| format!("ボリュームラベル取得タスクに失敗: {e}"))?
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = drive_letter;
        Ok(None)
    }
}

#[tauri::command]
pub(crate) async fn list_optical_drives() -> Result<Vec<OpticalDrive>, String> {
    #[cfg(target_os = "windows")]
    {
        tauri::async_runtime::spawn_blocking(list_optical_drives_impl)
            .await
            .map_err(|e| format!("ドライブ情報取得タスクに失敗: {e}"))?
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("この機能はWindows専用です。".to_string())
    }
}

#[tauri::command]
pub(crate) async fn create_iso_from_drive(
    app: tauri::AppHandle,
    cancellation_state: tauri::State<'_, IsoCancellationState>,
    request: CreateIsoRequest,
) -> Result<CreateIsoResult, String> {
    #[cfg(target_os = "windows")]
    {
        let cancel_flag = cancellation_state.drive.clone();
        tauri::async_runtime::spawn_blocking(move || {
            cancel_flag.store(false, Ordering::Relaxed);
            let drive_letter = normalize_drive_letter(&request.drive_letter)?;
            if !is_optical_drive_impl(&drive_letter) {
                return Err(format!("{drive_letter} は光学ドライブ(CD/DVD)ではありません。"));
            }

            let total_drive_bytes = optical_drive_size_bytes_impl(&drive_letter);
            emit_progress(
                &app,
                IsoProgressEvent {
                    operation: "drive".to_string(),
                    phase: "start".to_string(),
                    processed: 0,
                    total: total_drive_bytes,
                    unit: "bytes".to_string(),
                    percent: Some(0.0),
                    message: "ドライブISO作成を開始しました".to_string(),
                    speed_mib_s: None,
                },
            );

            let output_path = PathBuf::from(request.output_path.trim());
            if output_path.as_os_str().is_empty() {
                return Err("出力先パスを指定してください。".to_string());
            }
            if let Some(parent) = output_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("出力先フォルダの作成に失敗: {e}"))?;
            }

            let mut reader = open_optical_device(&drive_letter)?;
            let writer_file = fs::OpenOptions::new()
                .create(true)
                .truncate(true)
                .write(true)
                .open(&output_path)
                .map_err(|e| format!("出力ファイルを開けませんでした: {e}"))?;
            let mut writer = BufWriter::new(writer_file);

            let started = Instant::now();
            let mut total_bytes: u64 = 0;
            let mut buffer = vec![0u8; 1024 * 1024];
            let mut last_progress_emit = Instant::now();

            loop {
                if cancel_flag.load(Ordering::Relaxed) {
                    emit_progress(
                        &app,
                        IsoProgressEvent {
                            operation: "drive".to_string(),
                            phase: "canceled".to_string(),
                            processed: total_bytes,
                            total: total_drive_bytes,
                            unit: "bytes".to_string(),
                            percent: None,
                            message: "ドライブISO作成をキャンセルしました".to_string(),
                            speed_mib_s: None,
                        },
                    );
                    let _ = fs::remove_file(&output_path);
                    return Err("キャンセルされました。".to_string());
                }

                let read_len = reader.read(&mut buffer).map_err(|e| {
                    format!("ディスク読取に失敗しました ({} bytes地点): {e}", total_bytes)
                })?;
                if read_len == 0 {
                    break;
                }

                writer.write_all(&buffer[..read_len]).map_err(|e| {
                    format!("ISO書込に失敗しました ({} bytes地点): {e}", total_bytes)
                })?;
                total_bytes += read_len as u64;

                if last_progress_emit.elapsed().as_millis() >= 200 {
                    let percent = total_drive_bytes.and_then(|t| {
                        if t == 0 {
                            None
                        } else {
                            Some((total_bytes as f64 / t as f64) * 100.0)
                        }
                    });
                    let elapsed_sec = started.elapsed().as_secs_f64();
                    let speed_mib_s = if elapsed_sec > 0.0 {
                        Some(total_bytes as f64 / (1024.0 * 1024.0) / elapsed_sec)
                    } else {
                        None
                    };
                    emit_progress(
                        &app,
                        IsoProgressEvent {
                            operation: "drive".to_string(),
                            phase: "copying".to_string(),
                            processed: total_bytes,
                            total: total_drive_bytes,
                            unit: "bytes".to_string(),
                            percent,
                            message: format!("ドライブからコピー中: {} bytes", total_bytes),
                            speed_mib_s,
                        },
                    );
                    last_progress_emit = Instant::now();
                }
            }

            writer
                .flush()
                .map_err(|e| format!("ISO書込のフラッシュに失敗しました: {e}"))?;

            // ボリュームラベルが指定されていれば PVD を書き換える
            let applied_label = request
                .volume_label
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);

            let label_note = if let Some(ref lbl) = applied_label {
                patch_iso_volume_label(&output_path, lbl)
                    .map_err(|e| format!("ボリュームラベルの適用に失敗: {e}"))?;
                format!("ボリュームラベル適用: {}\n", lbl.to_uppercase())
            } else {
                String::new()
            };

            let elapsed_sec = started.elapsed().as_secs_f64();
            let copied_mib = total_bytes as f64 / (1024.0 * 1024.0);
            let speed_mib_s = if elapsed_sec > 0.0 {
                copied_mib / elapsed_sec
            } else {
                0.0
            };

            let command_output = format!(
                "raw copy 完了\nデバイス: \\.\\{}\n出力: {output}\n{label}コピー量: {bytes} bytes ({mib:.2} MiB)\n所要時間: {sec:.2} sec\n平均速度: {speed:.2} MiB/s",
                drive_letter,
                output = output_path.to_string_lossy(),
                label = label_note,
                bytes = total_bytes,
                mib = copied_mib,
                sec = elapsed_sec,
                speed = speed_mib_s
            );

            emit_progress(
                &app,
                IsoProgressEvent {
                    operation: "drive".to_string(),
                    phase: "completed".to_string(),
                    processed: total_bytes,
                    total: Some(total_bytes),
                    unit: "bytes".to_string(),
                    percent: Some(100.0),
                    message: "ドライブISO作成が完了しました".to_string(),
                    speed_mib_s: None,
                },
            );

            Ok(CreateIsoResult {
                output_path: output_path.to_string_lossy().to_string(),
                bytes_written: total_bytes,
                command_output,
            })
        })
        .await
        .map_err(|e| format!("ISO作成タスクに失敗: {e}"))?
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = request;
        Err("この機能はWindows専用です。".to_string())
    }
}

#[tauri::command]
pub(crate) fn cancel_iso_operation(
    app: tauri::AppHandle,
    cancellation_state: tauri::State<'_, IsoCancellationState>,
    operation: String,
) -> Result<(), String> {
    let cancel_flag = operation_cancel_flag(&operation, &cancellation_state)?;
    cancel_flag.store(true, Ordering::Relaxed);

    emit_progress(
        &app,
        IsoProgressEvent {
            operation,
            phase: "cancel-requested".to_string(),
            processed: 0,
            total: None,
            unit: "items".to_string(),
            percent: None,
            message: "キャンセル要求を受け付けました。処理中のフェーズ完了後に停止します。"
                .to_string(),
            speed_mib_s: None,
        },
    );

    Ok(())
}
