#!/usr/bin/env bash
# 產生範例機台的 HMI 設定，並以 GeneralMachineHmi 自己的 load_config 載入（P2 驗收）。
# 環境變數：HMI_DIR（預設 ../GeneralMachineHmi）。不連 PLC，也不驗證畫面外觀。
# 退出碼：0 通過、1 失敗、3 未執行（缺工具或專案）。
set -uo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
hmi=${HMI_DIR:-$root/../GeneralMachineHmi}
command -v cargo >/dev/null 2>&1 || { echo "未執行：找不到 cargo" >&2; exit 3; }
[[ -f $hmi/Cargo.toml ]] || { echo "未執行：找不到 $hmi" >&2; exit 3; }

run_hmi_check() {
    local config_dir=$1
    local label=$2
    # HMI 主程式載入失敗時也以 0 結束，所以看輸出：載入成功才會印出畫面清單。
    local log
    log=$(cd "$work" && cargo run -q --manifest-path "$hmi/Cargo.toml" -- "$config_dir" 2>&1)
    if ! grep -q "已載入視圖" <<<"$log" || grep -qE "個錯誤|警告：" <<<"$log"; then
        echo "$log" >&2
        echo "失敗：HMI 無法載入設定 $label" >&2
        exit 1
    fi
    echo "通過：$label（$(grep -c "已載入視圖" <<<"$log") 個畫面）"
}

work=$(mktemp -d) || exit 1
trap 'rm -rf "$work"' EXIT
for mode in "" --draft; do
    out=$work/hmi$mode
    cargo run -q --manifest-path "$root/Cargo.toml" -p machinemodel -- \
        export-hmi "$root/st-export/tests/fixtures/cyl_station/machine.yaml" --out "$out" $mode >/dev/null ||
        { echo "失敗：export-hmi $mode" >&2; exit 1; }
    grep -q "type: message_board" "$out/config/views/overview.yaml" ||
        { echo "失敗：overview.yaml 缺少 at_state 的 message_board ($mode)" >&2; exit 1; }
    run_hmi_check "$out/config" "${mode:-正式}"
done

# 額外驗證 numeric_input、selector 與 message_board 三種新卡片皆能通過 GeneralMachineHmi load_config。
sample=$work/sample
mkdir -p "$sample/types" "$sample/hmi" "$work/sample-out"
cat >"$sample/types/p2_demo.yaml" <<'EOF'
id: p2_demo
version: 1
title: P2 卡片驗證機台
ctrl:
  man_start: { type: bool, label: 啟動, action: pulse }
  man_mode:
    type: int16
    label: 運轉模式
    values:
      0: 停止
      2: 自動
      5: 手動
  par_speed: { type: int16, label: 速度, unit: '%', min: 0, max: 100, default: 50 }
  at_state:
    type: int16
    label: 機台狀態
    values:
      0: 停止
      2: 自動
  at_running: { type: bool, label: 運轉中 }
  error_estop: { message: 緊急停止, priority: 90 }
EOF
cat >"$sample/machine.yaml" <<'EOF'
schema_version: 2
machine:
  id: p2_demo
  plcs:
    - { id: plc1, family: inovance_easy }
units:
  - id: machine
    type: p2_demo
    type_version: 1
    bind:
      man_start: plc1.M_Start
      man_mode: plc1.D_Mode
      par_speed: plc1.D_Speed
      at_state: plc1.D_State
      at_running: plc1.M_Running
      error_estop: plc1.M_Estop
tags:
  - { id: plc1.M_Start, address: M0, type: bool }
  - { id: plc1.D_Mode, address: D0, type: int16 }
  - { id: plc1.D_Speed, address: D1, type: int16 }
  - { id: plc1.D_State, address: D2, type: int16 }
  - { id: plc1.M_Running, address: M1, type: bool }
  - { id: plc1.M_Estop, address: M2, type: bool, safety_monitor: true }
EOF
cat >"$sample/hmi/signoff.yaml" <<'EOF'
buttons:
  - { pin: machine.man_start, permission: P01, confirm: false, confirmed: true }
selectors:
  - { pin: machine.man_mode, permission: P02, confirm: true, confirmed: true }
parameters:
  - { pin: machine.par_speed, permission: P03, confirm: true, confirmed: true }
EOF
cargo run -q --manifest-path "$root/Cargo.toml" -p machinemodel -- \
    export-hmi "$sample/machine.yaml" --out "$work/sample-out" >/dev/null ||
    { echo "失敗：export-hmi sample" >&2; exit 1; }
grep -q "type: selector" "$work/sample-out/config/views/overview.yaml" ||
    { echo "失敗：sample overview.yaml 缺少 selector" >&2; exit 1; }
grep -q "type: message_board" "$work/sample-out/config/views/overview.yaml" ||
    { echo "失敗：sample overview.yaml 缺少 message_board" >&2; exit 1; }
grep -q "type: numeric_input" "$work/sample-out/config/views/parameters.yaml" ||
    { echo "失敗：sample parameters.yaml 缺少 numeric_input" >&2; exit 1; }
run_hmi_check "$work/sample-out/config" "三種新卡片（message_board／numeric_input／selector）"
