# OpenPLC 行為驗證（STruC++）

以夾具機台（`st-export/tests/fixtures/`，不是標準類型）確認匯出的 ST 行為。測試檔內容為草稿，尚待使用者確認。通過**不**代表實機驗證通過。

## 工具

- STruC++ v1.0.0（linux-x64 release `strucpp-linux-x64.tar.gz`，sha256 `611bd8bfe1efed094e6daceef19c5473856c2389c29a5e1ea876aa528d70875a`）
- `g++`、`python3`（併合 Editor 專案用）

## 一行指令

    STRUCPP=/path/to/strucpp scripts/verify-openplc.sh

未設 `STRUCPP` 時使用 `PATH` 上的 `strucpp`。退出碼：`0` 通過、`1` 匯出或測試失敗、`3` 缺工具（顯示「未執行」，不算通過）。這支腳本與 `cargo test` 無關。

## 手動操作

在專案根目錄執行。`--out` 的資料夾必須不存在或是空的。

    F=st-export/tests/fixtures/cyl_station
    cargo run -p machinemodel -- export-st $F/machine.yaml --target openplc --out /tmp/cyl_station

整包測試（呼叫 `machine_logic`）：

    strucpp /tmp/cyl_station/machine.st --test $F/tests/machine.test.st

單一類型測試要多帶包裝 FB（`TEST` 區塊直接呼叫 FB 時 `VAR_IN_OUT` 不寫回）：

    strucpp /tmp/cyl_station/machine.st $F/tests/fx_cylinder.wrapper.st --test $F/tests/fx_cylinder.test.st

`fx_station`、`fx_machine` 比照辦理。只編譯不測試：

    strucpp /tmp/cyl_station/machine.st -o /tmp/cyl_station/machine.cpp

## OpenPLC Editor 專案（階段 B2）

    cargo run -p machinemodel -- export-st $F/machine.yaml --target openplc-editor --out /tmp/cyl_editor

輸出 `machine.openplc.yaml`（`openplc_tcp` 副本，位址自動配置）、`types/`、`symbols.csv` 與 `project/`（以 OpenPLC Editor v4 開啟的專案資料夾）。專案格式依 Editor v4.4.1 原始碼推得，**未在 Editor 或 Runtime 上開啟、部署過**。

限制：綁到 ST 接腳的字串 Tag 無法匯出（`%MW` 字組陣列不能當 `STRING`）；沒有綁定的字串與陣列逐元素宣告。

`scripts/verify-openplc.sh` 會以 `scripts/assemble-editor-project.py` 把專案併成含 `AT` 位址的單一 `.st` 後編譯並跑同一批測試；這不是 Editor 本身的轉譯器。

## 端到端（Runtime v4 ＋ DataService）

已於 2027-01-01 以 Editor／Runtime v4.4.1 跑通。腳本在 `DataService` 的 `scripts/verify-openplc-e2e.sh`，環境變數見檔頭。腳本會覆蓋 Runtime 上的程式，**只能指向測試用 Runtime**。

啟動測試用 Runtime（只綁本機）：

```sh
docker run -d --name openplc-e2e -p 127.0.0.1:8443:8443 -p 127.0.0.1:502:502 \
  --cap-add=SYS_NICE --cap-add=SYS_RESOURCE \
  -v openplc-e2e-data:/var/run/runtime ghcr.io/autonomy-logic/openplc-runtime:v4.4.1
```

（實測時用的是當時的 `latest`，映像標籤版本為 v4.4.1；`:v4.4.1` 這個標籤名稱未另外確認。）

`openplc-cli`：下載 `OpenPLC.Editor-4.4.1.AppImage`（sha256 `7f1ea9a59bbba67e3eb317cb5d2bcaca117d1a32f79067a53b228fa9e80dc81d`）。系統缺 Electron 函式庫時，可 `--appimage-extract` 後在容器內執行：

```dockerfile
FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates libgtk-3-0 libnss3 libnspr4 libasound2 libgbm1 libxss1 libxtst6 libatk-bridge2.0-0 libdrm2 libxkbcommon0 libcups2 libsecret-1-0 libudev1
```

容器以 `--network host` 掛載解開的目錄，執行 `squashfs-root/AppRun --no-sandbox --ozone-platform=headless --cli …`。`TMPDIR` 需指到同一個掛載目錄，腳本的匯出結果才看得到。本機這次的包裝腳本在 `/var/tmp/openplc-editor-4.4.1/openplc-cli`。
