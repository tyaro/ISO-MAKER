import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { save } from "@tauri-apps/plugin-dialog";

type OpticalDrive = {
  driveLetter: string;
  volumeName?: string | null;
};

type CreateIsoResult = {
  outputPath: string;
  bytesWritten: number;
  commandOutput: string;
};

type IsoProgressEvent = {
  operation: "drive" | string;
  phase: string;
  processed: number;
  total?: number | null;
  unit: string;
  percent?: number | null;
  message: string;
  speedMibS?: number | null;
};

type ActiveProgress = {
  operation: string;
  startedAt: number;
};

const STORAGE_KEY_LAST_OUTPUT_DIR = "iso-maker-last-output-dir";

function loadLastOutputDir(): string {
  return localStorage.getItem(STORAGE_KEY_LAST_OUTPUT_DIR) ?? "C:\\Users\\Public";
}

function saveLastOutputDir(filePath: string) {
  const lastSlash = Math.max(filePath.lastIndexOf("\\"), filePath.lastIndexOf("/"));
  if (lastSlash > 0) {
    localStorage.setItem(STORAGE_KEY_LAST_OUTPUT_DIR, filePath.substring(0, lastSlash));
  }
}

const driveSelect = document.querySelector<HTMLSelectElement>("#drive-select");
const outputDriveInput = document.querySelector<HTMLInputElement>("#output-path-drive");
const browseOutputDriveBtn = document.querySelector<HTMLButtonElement>("#browse-output-drive");
const labelDriveInput = document.querySelector<HTMLInputElement>("#volume-label-drive");
const refreshBtn = document.querySelector<HTMLButtonElement>("#refresh-drives");
const createBtn = document.querySelector<HTMLButtonElement>("#create-iso");

const progressPhaseEl = document.querySelector<HTMLElement>("#progress-phase");
const progressPercentEl = document.querySelector<HTMLElement>("#progress-percent");
const progressSpeedEl = document.querySelector<HTMLElement>("#progress-speed");
const progressCountEl = document.querySelector<HTMLElement>("#progress-count");
const progressEtaEl = document.querySelector<HTMLElement>("#progress-eta");
const progressFillEl = document.querySelector<HTMLElement>("#progress-fill");
const progressDetailEl = document.querySelector<HTMLElement>("#progress-detail");
const cancelOperationBtn = document.querySelector<HTMLButtonElement>("#cancel-operation");
const statusEl = document.querySelector<HTMLElement>("#status");
const logEl = document.querySelector<HTMLElement>("#command-log");

let activeProgress: ActiveProgress | null = null;
let lastProgressPercent = 0;

function setStatus(message: string, isError = false) {
  if (!statusEl) return;
  statusEl.textContent = message;
  statusEl.classList.toggle("error", isError);
}

function setLog(message: string) {
  if (!logEl) return;
  logEl.textContent = message;
}

function normalizeIsoPath(path: string) {
  return path.toLowerCase().endsWith(".iso") ? path : `${path}.iso`;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KiB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(2)} MiB`;
  return `${(bytes / 1024 / 1024 / 1024).toFixed(2)} GiB`;
}

function formatEta(seconds: number) {
  const sec = Math.max(0, Math.round(seconds));
  const mm = Math.floor(sec / 60).toString().padStart(2, "0");
  const ss = (sec % 60).toString().padStart(2, "0");
  return `${mm}:${ss}`;
}

function phaseLabel(progress: IsoProgressEvent) {
  const phaseMap: Record<string, string> = {
    start: "開始",
    copying: "コピー中",
    "cancel-requested": "キャンセル待機中",
    canceled: "キャンセル済",
    completed: "完了",
  };
  return phaseMap[progress.phase] ?? progress.phase;
}

function computePercent(progress: IsoProgressEvent): number {
  const pp =
    typeof progress.percent === "number" && Number.isFinite(progress.percent)
      ? Math.max(0, Math.min(100, progress.percent))
      : null;

  if (pp != null) return pp;

  if (typeof progress.total === "number" && progress.total > 0) {
    const ratio = (progress.processed / progress.total) * 100;
    return Math.max(0, Math.min(100, ratio));
  }

  if (progress.phase === "start") return 0;
  if (progress.phase === "completed") return 100;
  if (progress.phase === "canceled") return lastProgressPercent;
  return Math.min(99, Math.max(lastProgressPercent, 1));
}

function updateProgressUi(progress: IsoProgressEvent) {
  if (!activeProgress || activeProgress.operation !== progress.operation || progress.phase === "start") {
    activeProgress = { operation: progress.operation, startedAt: Date.now() };
    lastProgressPercent = 0;
  }

  const percent = computePercent(progress);
  lastProgressPercent = percent;

  if (progressPhaseEl) {
    progressPhaseEl.textContent = `ディスク ISO: ${phaseLabel(progress)}`;
  }

  if (progressFillEl) {
    progressFillEl.classList.remove("indeterminate");
    progressFillEl.style.width = `${percent.toFixed(1)}%`;
  }

  if (progressPercentEl) {
    progressPercentEl.textContent = `${percent.toFixed(1)}%`;
  }

  if (progressSpeedEl) {
    if (typeof progress.speedMibS === "number" && progress.speedMibS > 0) {
      progressSpeedEl.textContent = `${progress.speedMibS.toFixed(1)} MiB/s`;
    } else {
      progressSpeedEl.textContent = "";
    }
  }

  if (progressCountEl) {
    if (typeof progress.total === "number" && progress.total > 0) {
      progressCountEl.textContent = `${formatBytes(progress.processed)} / ${formatBytes(progress.total)}`;
    } else if (progress.processed > 0) {
      progressCountEl.textContent = formatBytes(progress.processed);
    } else {
      progressCountEl.textContent = "";
    }
  }

  if (progressDetailEl) {
    progressDetailEl.textContent = "";
  }

  if (progressEtaEl) {
    if (activeProgress && percent > 0 && percent < 100 && progress.phase !== "cancel-requested") {
      const elapsedSec = (Date.now() - activeProgress.startedAt) / 1000;
      const etaSec = (elapsedSec * (100 - percent)) / percent;
      progressEtaEl.textContent = `ETA ${formatEta(etaSec)}`;
    } else if (progress.phase === "completed") {
      progressEtaEl.textContent = "ETA 00:00";
    } else if (progress.phase === "cancel-requested") {
      progressEtaEl.textContent = "キャンセル待機";
    } else {
      progressEtaEl.textContent = "ETA --:--";
    }
  }
}

function setBusy(isBusy: boolean) {
  if (createBtn) createBtn.disabled = isBusy;
  if (browseOutputDriveBtn) browseOutputDriveBtn.disabled = isBusy;
  if (refreshBtn) refreshBtn.disabled = isBusy;
  if (cancelOperationBtn) cancelOperationBtn.disabled = !isBusy;
}

async function fetchDriveVolumeLabel(driveLetter: string): Promise<string | null> {
  try {
    return await invoke<string | null>("get_drive_volume_label", { driveLetter });
  } catch {
    return null;
  }
}

function renderDrives(drives: OpticalDrive[]) {
  if (!driveSelect) return;
  driveSelect.innerHTML = "";
  if (drives.length === 0) {
    const opt = document.createElement("option");
    opt.value = "";
    opt.textContent = "光学ドライブが見つかりません";
    driveSelect.appendChild(opt);
    driveSelect.disabled = true;
    return;
  }
  driveSelect.disabled = false;
  drives.forEach((drive) => {
    const opt = document.createElement("option");
    opt.value = drive.driveLetter;
    const vol = drive.volumeName?.trim() ? ` (${drive.volumeName})` : "";
    opt.textContent = `${drive.driveLetter}${vol}`;
    driveSelect.appendChild(opt);
  });
  void onDriveSelected(drives[0].driveLetter);
}

async function onDriveSelected(driveLetter: string) {
  if (!labelDriveInput) return;
  // ドライブ切り替え時は常にディスクラベルを再取得してフィールドを更新する
  labelDriveInput.dataset.userEdited = "false";
  const label = await fetchDriveVolumeLabel(driveLetter);
  // まだユーザーが手動編集していなければ反映
  if (labelDriveInput.dataset.userEdited !== "true") {
    labelDriveInput.value = label ?? "";
  }
}

async function refreshDrives() {
  setStatus("光学ドライブを検索中...");
  try {
    const drives = await invoke<OpticalDrive[]>("list_optical_drives");
    renderDrives(drives);
    setStatus(drives.length > 0 ? "光学ドライブを取得しました。" : "CD/DVD ドライブが見つかりません。", drives.length === 0);
  } catch (error) {
    setStatus(`ドライブ取得に失敗: ${String(error)}`, true);
  }
}

async function browseOutputPath(input: HTMLInputElement | null | undefined) {
  if (!input) return;
  const lastDir = loadLastOutputDir();
  const selected = await save({
    title: "ISOの保存先を選択",
    defaultPath: `${lastDir}\\disc.iso`,
    filters: [{ name: "ISO Image", extensions: ["iso"] }],
  });
  if (typeof selected === "string" && selected.trim()) {
    const normalized = normalizeIsoPath(selected.trim());
    input.value = normalized;
    saveLastOutputDir(normalized);
  }
}

async function createIsoFromDrive() {
  const driveLetter = driveSelect?.value;
  const outputPath = outputDriveInput?.value.trim();
  const volumeLabel = labelDriveInput?.value.trim();

  if (!driveLetter) {
    setStatus("ドライブを選択してください。", true);
    return;
  }
  if (!outputPath) {
    setStatus("出力先パスを入力してください。", true);
    return;
  }

  setBusy(true);
  setStatus("ディスクから ISO 作成中...");
  setLog("raw copy 実行中...");

  try {
    const result = await invoke<CreateIsoResult>("create_iso_from_drive", {
      request: { driveLetter, outputPath, volumeLabel: volumeLabel || null },
    });
    saveLastOutputDir(result.outputPath);
    setStatus(`完了: ${result.outputPath}\nコピー量: ${formatBytes(result.bytesWritten)}`);
    setLog(result.commandOutput || "(出力ログなし)");
  } catch (error) {
    setStatus(`ISO 作成に失敗: ${String(error)}`, true);
    setLog(String(error));
  } finally {
    setBusy(false);
  }
}

window.addEventListener("DOMContentLoaded", () => {
  void listen<IsoProgressEvent>("iso-progress", (event) => {
    const progress = event.payload;
    updateProgressUi(progress);

    if (cancelOperationBtn) {
      cancelOperationBtn.disabled = progress.phase === "completed" || progress.phase === "canceled";
    }

    const phaseTxt = phaseLabel(progress);
    setStatus(`[ディスク ISO] ${phaseTxt} - ${progress.message}`);

    if (progress.phase === "completed" || progress.phase === "canceled") {
      setLog(`[ディスク ISO] ${phaseTxt}\n\n${logEl?.textContent ?? ""}`);
      activeProgress = null;
    }
  });

  cancelOperationBtn?.addEventListener("click", async () => {
    if (!activeProgress) {
      setStatus("キャンセル対象の処理がありません。", true);
      return;
    }
    try {
      cancelOperationBtn.disabled = true;
      await invoke("cancel_iso_operation", { operation: activeProgress.operation });
    } catch (error) {
      setStatus(`キャンセル要求に失敗: ${String(error)}`, true);
      cancelOperationBtn.disabled = false;
    }
  });

  refreshBtn?.addEventListener("click", () => void refreshDrives());
  browseOutputDriveBtn?.addEventListener("click", () => void browseOutputPath(outputDriveInput));
  createBtn?.addEventListener("click", () => void createIsoFromDrive());

  driveSelect?.addEventListener("change", () => {
    const dl = driveSelect.value;
    if (dl) void onDriveSelected(dl);
  });

  labelDriveInput?.addEventListener("input", () => {
    if (labelDriveInput) labelDriveInput.dataset.userEdited = "true";
  });

  const lastDir = loadLastOutputDir();
  if (outputDriveInput && !outputDriveInput.value) outputDriveInput.value = `${lastDir}\\disc.iso`;

  if (progressPhaseEl) progressPhaseEl.textContent = "待機中";
  if (progressPercentEl) progressPercentEl.textContent = "0%";
  if (progressEtaEl) progressEtaEl.textContent = "ETA --:--";
  if (progressFillEl) {
    progressFillEl.classList.remove("indeterminate");
    progressFillEl.style.width = "0%";
  }

  setLog("ここに実行ログを表示します。\n- ディスク ISO: raw copy ログ");
  void refreshDrives();

  // ── Help modal ──
  const helpBtn = document.querySelector<HTMLButtonElement>("#help-btn");
  const helpModal = document.querySelector<HTMLDialogElement>("#help-modal");
  const helpClose = document.querySelector<HTMLButtonElement>("#help-close");

  helpBtn?.addEventListener("click", () => helpModal?.showModal());
  helpClose?.addEventListener("click", () => helpModal?.close());
  helpModal?.addEventListener("click", (e) => {
    // クリックした場所がダイアログ内側の外（backdrop）なら閉じる
    const rect = helpModal.getBoundingClientRect();
    const inDialog =
      e.clientX >= rect.left && e.clientX <= rect.right &&
      e.clientY >= rect.top  && e.clientY <= rect.bottom;
    if (!inDialog) helpModal.close();
  });
});
