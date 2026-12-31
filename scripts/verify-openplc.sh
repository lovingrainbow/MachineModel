#!/usr/bin/env bash
# 匯出每個夾具機台並用 STruC++ 跑行為測試（Plan 4 Task A2）。
# 每台夾具匯出兩種目標：單一 ST 檔（openplc）與 Editor 專案（openplc-editor，含 AT 位址，
# 併成單一 .st 後編譯）。Editor 與 Runtime 本身未執行。
# 用法：scripts/verify-openplc.sh    （STRUCPP=<strucpp 路徑> 可覆寫 PATH 上的工具）
# 退出碼：0 全部通過；1 匯出或測試失敗；3 缺工具，未執行。
set -u

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
strucpp="${STRUCPP:-strucpp}"

for tool in "$strucpp" g++ cargo python3; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "未執行：找不到 $tool（行為驗證沒有執行，不算通過）" >&2
        exit 3
    fi
done
strucpp="$(command -v "$strucpp")"
case "$strucpp" in /*) ;; *) strucpp="$PWD/$strucpp" ;; esac

work="$(mktemp -d)" || exit 1
trap 'rm -rf "$work"' EXIT
cd "$root" || exit 1

failed=0
ran=0
for fixture in st-export/tests/fixtures/*/; do
    fixture="${fixture%/}"
    [ -f "$fixture/machine.yaml" ] || continue
    name="$(basename "$fixture")"
    out="$work/$name"
    echo "== 夾具 $name：匯出"
    if ! cargo run --quiet -p machinemodel -- export-st "$fixture/machine.yaml" --target openplc --out "$out"; then
        echo "失敗：$name 匯出失敗" >&2
        failed=1
        continue
    fi
    echo "== 夾具 $name：匯出 Editor 專案並以 AT 位址編譯"
    editor="$work/$name-editor"
    if ! cargo run --quiet -p machinemodel -- export-st "$fixture/machine.yaml" --target openplc-editor --out "$editor" >/dev/null ||
        ! python3 -I "$root/scripts/assemble-editor-project.py" "$editor/project" "$editor/assembled.st" ||
        ! (cd "$editor" && "$strucpp" assembled.st -o assembled.cpp); then
        echo "失敗：$name 的 Editor 專案無法編譯" >&2
        failed=1
        continue
    fi
    for test in "$fixture"/tests/*.test.st; do
        [ -f "$test" ] || continue
        id="$(basename "$test" .test.st)"
        wrapper="$fixture/tests/$id.wrapper.st"
        for program in "$out/machine.st" "$editor/assembled.st"; do
            sources=("$program")
            [ -f "$wrapper" ] && sources+=("$root/$wrapper")
            echo "== 夾具 $name：測試 $id（$(basename "$program")）"
            ran=$((ran + 1))
            # 在暫存目錄執行，避免編譯產物落在原始碼目錄。
            (cd "$(dirname "$program")" && "$strucpp" "${sources[@]}" --test "$root/$test") || failed=1
        done
    done
done

if [ "$ran" -eq 0 ] && [ "$failed" -eq 0 ]; then
    echo "未執行：沒有任何測試檔被執行" >&2
    exit 3
fi
if [ "$failed" -ne 0 ]; then
    echo "行為驗證失敗" >&2
    exit 1
fi
echo "行為驗證通過（$ran 次測試檔執行）。Editor／Runtime 與實機驗證：未做。"
