# 以 softPLC 先行驗證，傳統 PLC 驗證延後

匯出器原本只以匯川 H5U／Easy 為目標，但驗證卡在需要實機與 AutoShop。決定先用 OpenPLC 做編譯與行為驗證（STruC++，其後 Runtime v4 經 Modbus 接 DataService），AutoShop 格式與實機驗證延後；OpenPLC 只是驗證目標，不是匯出目標。

## Considered Options

- **CODESYS／TwinCAT**：IEC 61131-3 支援較完整，但需要 Windows IDE，難以一行指令自動跑完。

## Consequences

- OpenPLC 通過不代表匯川版正確：計時器、位址與型別行為可能有差異。（`VAR_IN_OUT` 在 STruC++ v1.0.0 產生的程式中同樣是複製進出。）
- `.st` 旁檔限兩邊共通的語法（LiteST 子集，不含 `REGION`）。
- 端到端階段需要在 `plc-common` 新增只供驗證使用的 `openplc` 家族。
