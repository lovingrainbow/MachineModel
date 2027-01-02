# PLCDriver 非 MBAP 家族單筆寫入報文缺口盤點與修復規劃

> 盤點日期：2027-01-02  
> 盤點對象：`D:\Source\PLCDriver\crates\mm-drivers\src\lib.rs`（`DriverKind` 共 77 個變體）  
> 核心問題：`build_protocol_frame(kind, station, address, length, is_write)` 簽章**沒有 `payload: &[u8]`**，所有未走 `is_mbap_write_kind` 或 `rtu_write_frame` 的寫入都只帶長度／空資料，**不會把寫入值送出**。

## 1. 總覽分類（77 個 `DriverKind`：14＋2＋21＋1＋39＝77）

| 類別 | 數量 | 狀態 | 變體 |
|---|---|---|---|
| MBAP 寫入路徑（`is_mbap_write_kind`） | 14 | 已帶值（含第一批 5 個，2027-01-02 修復，mock TCP 通過、未實機） | `ModbusTcp`、`ModbusUdp`、`InovanceEasyTcp`、`InovanceH3uTcp`、`InovanceH5uTcp`、`InovanceAmTcp`、`DeltaDvpTcp`、`DeltaAsTcp`、`DeltaSerialAsciiTcp`、`XinjeTcp`、`XinjeInternalNet`、`XinjeSerialTcp`、`RobotEstunTcp`、`OpenplcTcp` |
| RTU 寫入路徑（`rtu_write_frame`） | 2 | 已修復（`9752910`，pty 測試通過，未實機） | `ModbusRtuOverTcp`、`InovanceEasySerial` |
| 第二批：高頻工業 PLC 專有協定 | 21 | **已由 `mm-113` 撤回**（原 `136a3f4` 之 `build_protocol_write_frame` 封包有誤，仍缺正確寫入組包） | 見第二批清單（共 21 個變體） |
| 獨立項目：Modbus ASCII Over TCP | 1 | **缺值欄位**（待實作 LRC + ASCII 寫入組包） | `ModbusAsciiOverTcp` |
| 第三批：EtherNet/IP / CIP 與其他預設 fallback 變體（含 `Simulator`） | 39 | **缺值欄位**（落入 `build_protocol_frame` CIP fallback；其中 `Simulator` 為模擬器） | 見第三批清單（共 39 個變體，含 `Simulator`） |

## 2. 分批修復規劃（依協定風險與現場常用度排序）

### 第一批：已在 `build_protocol_frame` 誤入 Modbus TCP 分支的 5 個變體（**已完成，2027-01-02**）
- `ModbusUdp`、`DeltaSerialAsciiTcp`、`XinjeInternalNet`、`XinjeSerialTcp`、`RobotEstunTcp`
- 已納入 `is_mbap_write_kind`，並補齊回歸測試 `crates/mm-drivers/tests/mbap_write_batch1.rs`（`mbap_write_batch1` 3/3、`modbus_fixes` 6/6、`serial_rtu` 11/11 通過；僅 mock Modbus TCP 驗證，未實機）。

### 第二批：高頻工業 PLC 專有協定（21 個變體；**封包實作已由 `mm-113` 撤回**）
- 原 `136a3f4` 曾新增 `build_protocol_write_frame(...) -> Option<Vec<u8>>` 並接進 `write_single`，涵蓋以下 21 個變體（先前文件誤計為 16 個）：
  `MelsecMcBinary`、`KeyenceMcBinary`、`PanasonicMcBinary`、`MelsecMcRBinary`、`MelsecMcAscii`、`KeyenceMcAscii`、`SiemensS7_1200/1500/300/400/200Smart/200`、`OmronFinsTcp/Udp`、`KeyenceNanoTcp`、`FatekProgramTcp`、`PanasonicMewtocolTcp`、`LSisFastEnet/CnetTcp`、`YokogawaLinkTcp`、`BeckhoffAds`。
- **狀態更正**：因該批封包組裝內容有誤，相關實作與測試已由 `mm-113` 撤回；以下 10 類共 21 個變體目前仍待逐一對照官方協定手冊重新實作與雙向驗證（mock server／實機）。
1. **Mitsubishi / Keyence / Panasonic MC Binary**（4）：`MelsecMcBinary`、`MelsecMcRBinary`、`KeyenceMcBinary`、`PanasonicMcBinary`
   - 需補齊 MC 3E Binary 寫入資料段與總長度欄位（`0x01 0x14`）。
2. **Mitsubishi / Keyence MC ASCII**（2）：`MelsecMcAscii`、`KeyenceMcAscii`
   - 需補齊 ASCII Hex 資料段與長度欄位（`1401`）。
3. **Siemens S7 ISO-on-TCP**（6）：`SiemensS7_1200`、`SiemensS7_1500`、`SiemensS7_300`、`SiemensS7_400`、`SiemensS7_200Smart`、`SiemensS7_200`
   - 需補齊 S7 Write Var 的 Data Item（`0x00 0x04` + bit/byte 長度 + payload）並修正 TPKT/COTP/S7 長度。
4. **Omron FINS**（2）：`OmronFinsTcp`、`OmronFinsUdp`
   - 需補齊 FINS Memory Area Write (`0102`) 的寫入資料並更新 TCP 長度。
5. **Keyence Nano 上位鏈路**（1）：`KeyenceNanoTcp`
   - 需在 `WRS <addr> <len> <val1> ...` 補齊寫入數值。
6. **FATEK 永宏**（1）：`FatekProgramTcp`
   - 需補齊寫入資料與 LRC 校驗。
7. **Panasonic Mewtocol**（1）：`PanasonicMewtocolTcp`
   - 現況寫入也誤送 `#RDD`，須改為 `#WDD` 並帶資料與 BCC。
8. **LSis XGT**（2）：`LSisFastEnet`、`LSisCnetTcp`
   - 需補齊 Write Variable 的資料長度與資料本體。
9. **Yokogawa FA-M3**（1）：`YokogawaLinkTcp`
   - 需補齊寫入資料本體。
10. **Beckhoff ADS/TCP**（1）：`BeckhoffAds`
    - 需補齊 ADS Write Request 的資料長度與 payload。

### 獨立項目：Modbus ASCII Over TCP（1 個變體）
- `ModbusAsciiOverTcp`（1）：需實作 LRC 與 ASCII 編碼的寫入組包，並補齊雙向測試。

### 第三批：EtherNet/IP / CIP 與其他預設 fallback 變體（39 個變體，含 `Simulator`）
- 現況：全部落入 `build_protocol_frame` 的 `_ =>`（CIP `0x4C`/`0x4D`）分支，共 39 個變體（先前文件誤計為 38／32 個），包含：
  - Allen-Bradley / CIP（7）：`AllenBradleyCip`、`AllenBradleyMicroCip`、`AllenBradleySlcNet`、`AllenBradleyPccc`、`AllenBradleyDf1Tcp`、`MelsecCipNet`、`OmronCipNet`
  - 其他 Melsec / Siemens / Omron / Keyence 舊協定（11）：`MelsecA1EBinary`、`MelsecA1EAscii`、`MelsecA3CTcp`、`MelsecFxSerialTcp`、`MelsecFxLinksTcp`、`SiemensFetchWrite`、`SiemensPpiTcp`、`OmronHostLinkTcp`、`OmronHostLinkCModeTcp`、`KeyenceDlEn1`、`KeyenceSr2000`
  - Fuji / Yaskawa / GE / Vigor / Toyota / Cimon / Turck（9）：`FujiSpbTcp`、`FujiSphNet`、`FujiCsType`、`YaskawaMemobusTcp`、`GeSrtpTcp`、`VigorTcp`、`ToyotaToyoPuc`、`CimonHmiTcp`、`TurckReaderTcp`
  - 機器人／CNC／儀表／其他（12，含 `Simulator`）：`RobotFanucNet`、`RobotEfortTcp`、`RobotKukaAvar`、`RobotYaskawaYrc`、`RobotAbbWeb`、`CncFanuc0i`、`InstDlt645Tcp`、`InstDlt698Tcp`、`InstRkcTempTcp`、`InstCjt188Tcp`、`OpenProtocolTcp`、`Simulator`
- 建議：在實際需要寫入前，**對未實作真實寫入組包的非模擬變體（38 個，不含 `Simulator`）回傳明確錯誤（而非送出缺值封包）**，再依現場使用的設備型號逐一對照手冊實作與補測。

## 3. 共同重構原則
1. 新增 `build_protocol_write_frame(kind, station, address, words, is_bit, payload: &[u8]) -> Result<Vec<u8>, DriverError>`（或改為明確 `Err(UnsupportedWrite)`），避免呼叫端誤用唯讀／只帶長度的 `build_protocol_frame`。
2. 每個修好的協定家族至少補 1 筆「檢查組出封包位元組含實際寫入值」的單元測試 + 1 筆 pty/mock TCP 寫入回讀測試。
