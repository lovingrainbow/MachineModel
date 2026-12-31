# MachineModel

以 Unit／Tag 描述機台，並由此導出點表與 PLC 程式。

## Language

**模型檢查**：
確認 `machine.yaml` 與類型檔符合規格的規則，不涉及任何 PLC 或執行環境。
_Avoid_: 驗證（單獨使用）

**編譯驗證**：
確認匯出的程式能通過目標平台的編譯器。
_Avoid_: 語法檢查

**行為驗證**：
在可執行的控制器上給定輸入、比對輸出，確認程式動作符合預期。
_Avoid_: 模擬測試、功能測試

**實機驗證**：
在實體 PLC 與 IO 上確認匯出的程式。
_Avoid_: 現場測試

**softPLC**：
以軟體執行 PLC 程式的控制器（如 OpenPLC、CODESYS、TwinCAT）。
_Avoid_: 模擬器

**傳統 PLC**：
廠商的實體控制器（如 Inovance H5U／Easy）。
_Avoid_: 硬體 PLC

**驗證目標**：
只用來證明匯出結果正確、不交付到機台上的平台。
_Avoid_: 測試平台

**匯出目標**：
匯出結果會交付到機台上使用的平台。
_Avoid_: 支援廠牌
