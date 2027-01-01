#!/usr/bin/env bash
# 產生範例機台的 HMI 設定，並以 GeneralMachineHmi 自己的 load_config 載入（P2 驗收）。
# 環境變數：HMI_DIR（預設 ../GeneralMachineHmi）。不連 PLC，也不驗證畫面外觀。
# 退出碼：0 通過、1 失敗、3 未執行（缺工具或專案）。
set -uo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
hmi=${HMI_DIR:-$root/../GeneralMachineHmi}
command -v cargo >/dev/null 2>&1 || { echo "未執行：找不到 cargo" >&2; exit 3; }
[[ -f $hmi/Cargo.toml ]] || { echo "未執行：找不到 $hmi" >&2; exit 3; }

work=$(mktemp -d) || exit 1
trap 'rm -rf "$work"' EXIT
for mode in "" --draft; do
    out=$work/hmi$mode
    cargo run -q --manifest-path "$root/Cargo.toml" -p machinemodel -- \
        export-hmi "$root/st-export/tests/fixtures/cyl_station/machine.yaml" --out "$out" $mode >/dev/null ||
        { echo "失敗：export-hmi $mode" >&2; exit 1; }
    # HMI 主程式載入失敗時也以 0 結束，所以看輸出：載入成功才會印出畫面清單。
    log=$(cd "$work" && cargo run -q --manifest-path "$hmi/Cargo.toml" -- "$out/config" 2>&1)
    if ! grep -q "已載入視圖" <<<"$log" || grep -qE "個錯誤|警告：" <<<"$log"; then
        echo "$log" >&2
        echo "失敗：HMI 無法載入設定 $mode" >&2
        exit 1
    fi
    echo "通過：${mode:-正式}（$(grep -c "已載入視圖" <<<"$log") 個畫面）"
done
