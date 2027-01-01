# Inovance H5U／Easy 匯出（備用路徑，未經實機驗證）

```
來源指紋：461064255fbec34e
類型版本：fx_cylinder 1、fx_machine 1、fx_station 1
實機驗證：未做（未經實機驗證）
```

本資料夾**不能匯入 AutoShop**；請依表格在 IDE 內手動建立，再貼上程式本體。

## 檔案

- `對照表.md`：以下表格的合併版，照章節順序輸入。
- `tables/*.csv`：同一內容的 CSV（第一行是說明，不是欄位列）。
- `fb/<類型>.body.st`：FB 的程式本體（旁檔去掉宣告區）。
- `main.st`：MAIN 程式本體。
- `symbols.csv`：IDE 變數名與 Tag id 的對照。

## 建議輸入順序

1. 結構。
2. 建立各功能塊（語言選 LiteST），輸入介面與區域變數，貼上本體；有巢狀時先建內層。
3. 全域變數表（含位址），再填結構變數的成員初始值。
4. 功能塊實例表。
5. 貼上 MAIN 本體，編譯。

## 未驗證事項

- 表格欄位：依編程手冊 V4.12.0.0 的畫面說明整理，未對照實際 AutoShop；「公開」欄未列出（結構變數須為 Private）。
- 匯入方式：AutoShop 的 CSV 匯入匯出格式未知（規格 §11 #21）。
- 定時器：旁檔使用的 `TON`、`INT_TO_TIME`、`TIME` 未見於手冊；手冊列的是 `TONR`／`TOFR`／`TPR`／`TACR`，`PT` 以 ms 表示。`.body.st` 沒有改寫。
- 掉電保持：由綁定位址決定（M／S／B／D／R／W 的 1000 起為保持區）；手冊另註明初始值只在不保持時有效。
- `STRING` 長度與中文編碼、字串初始值的跳脫寫法。
- 識別字長度上限：手冊 §7.3.2 命名規則未載明，未檢查。
- `INOUT` 是複製進出（小型 PLC）：HMI 在掃描週期中改結構變數，下次呼叫才進入 FB。
- 版本需求：LiteST 需 H5U 韌體 V5.14.0.0／Easy V5.67.0.0、AutoShop V4.8.1.0 以上。
- 程式行為：沒有在任何匯川 PLC 或模擬器上執行過。

## 本次匯出的警示

- [EXPORT] types[fx_cylinder].st：`tmr_ext` 是 TON；手冊只列出 TPR／TONR／TOFR／TACR，TON 能否編譯與語意未確認
- [EXPORT] types[fx_cylinder].st：`tmr_ret` 是 TON；手冊只列出 TPR／TONR／TOFR／TACR，TON 能否編譯與語意未確認
- [EXPORT] types[fx_machine].st：`tmr_comm` 是 TON；手冊只列出 TPR／TONR／TOFR／TACR，TON 能否編譯與語意未確認
- [EXPORT] tags[plc1.M_Reset]：位址 M0：手冊 §7.2.1 寫一般程式只可使用 M1～M7999，請確認
- [EXPORT] types[fx_cylinder].st：本體使用 `INT_TO_TIME`；手冊未列出（手冊定時器的 PT 是 ms 數值），需人工改寫或確認
- [EXPORT] types[fx_machine].st：本體使用 `INT_TO_TIME`；手冊未列出（手冊定時器的 PT 是 ms 數值），需人工改寫或確認
