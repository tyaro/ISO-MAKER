# ISO-MAKER

光学ドライブ（CD / DVD / Blu-ray）から ISO イメージを作成する Windows 向けデスクトップアプリです。  
[Tauri v2](https://tauri.app/) + Rust バックエンドで動作し、外部ツール不要です。

## 機能

- 光学ドライブを選択して **raw copy** で ISO を作成
- 0〜100% のリアルタイム進捗バー・速度・ETA 表示
- GUI なしで動作する **CUI モード**（引数付き起動）
- ISO 9660 ボリュームラベルを GUI / CUI から指定可能
- ダークモード対応

## 前提条件

- Windows 10 / 11
- [Node.js](https://nodejs.org/) 18 以上
- [Rust](https://rustup.rs/)（MSVC ツールチェーン）
- Tauri v2 ビルド要件（[公式ドキュメント](https://tauri.app/start/prerequisites/)）

## 開発起動

```bash
npm install
npm run tauri dev
```

## リリースビルド

```bash
npm run tauri build
```

成果物: `src-tauri/target/release/iso-maker.exe`  
インストーラー: `src-tauri/target/release/bundle/`

## GUI の使い方

1. **ドライブ** を選択（光学ドライブのみ表示）
2. **ボリュームラベル** を入力（空欄でディスクのラベルを使用）
3. **出力先** に保存パスを入力または「参照」で選択
4. **ディスクから ISO 作成** ボタンを押す
5. 進捗バーで完了まで待つ（**キャンセル** ボタンで中断可）

## CUI の使い方

```cmd
iso-maker.exe <ドライブ文字> <出力先.iso> [ボリュームラベル]
iso-maker.exe --cli D: C:\backup\disc.iso
iso-maker.exe E: C:\backup\movie.iso MY_LABEL
```

## 補足

- フォルダとファイルを同時指定した場合、両方をまとめてISO化します。
- 選択ファイルのみをISO化する場合、ファイル群の共通親フォルダからの相対構造を保持します。
- フォルダと選択ファイルを同時指定した場合、フォルダ配下の選択ファイルはその相対構造を保持し、フォルダ外の選択ファイルは `_selected_files/` 配下に構造保持して配置します。
- 事前プレビューには ISO 内の想定格納パスを表示します（表示件数が多い場合は先頭のみ表示）。

## 制約

- Windows 専用実装です。
- 光学ドライブの raw copy はデータディスク向けです（音楽CDやコピーガード付きディスク等は対象外）。
