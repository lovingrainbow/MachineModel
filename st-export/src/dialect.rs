//! 方言：產生器只透過 [`Dialect`] 取得名稱、型別與語法，新增目標 = 新增實作。

use machine_model::st_check::lite_type;
use machine_model::types::{DataType, ScalarType};

/// FB 呼叫的一個實參。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arg {
    pub pin: String,
    pub value: String,
    /// `true` 表示輸出實參（FB 寫到 `value`）。
    pub output: bool,
}

pub trait Dialect {
    /// Tag id（`plc1.Name`）→ 識別字。結果衝突由產生器報錯。
    fn identifier(&self, tag_id: &str) -> String;
    /// 型別名稱；沒有對應回 `None`（U25）。
    fn type_name(&self, ty: DataType) -> Option<String>;
    fn assign(&self, target: &str, source: &str) -> String;
    fn call(&self, instance: &str, args: &[Arg]) -> String;
    fn comment(&self, text: &str) -> String {
        format!("(*\n{text}\n*)")
    }
    /// 整包邏輯本體的行數上限。
    fn max_body_lines(&self) -> usize;
    /// FB 巢狀層數上限。
    fn max_fb_depth(&self) -> usize;
}

/// `OpenPLC`／`STruC++`。型別與資源上限沿用 `LiteST`：同一份旁檔要能兩邊使用（規格 §4.3）。
#[derive(Debug, Clone, Copy, Default)]
pub struct OpenPlcSt;

impl Dialect for OpenPlcSt {
    fn identifier(&self, tag_id: &str) -> String {
        tag_id.replace('.', "_")
    }

    fn type_name(&self, ty: DataType) -> Option<String> {
        // 字串不寫長度：STruC++ v1.0.0 的 `VAR_EXTERNAL` 會丟掉 `[n]`，與全域變數型別不合。
        // 因此一律是預設的 254，更長的沒有對應。
        if matches!(ty.scalar, ScalarType::Text(len) if len > 254) {
            return None;
        }
        lite_type(ty).map(str::to_owned)
    }

    fn assign(&self, target: &str, source: &str) -> String {
        format!("{target} := {source};")
    }

    fn call(&self, instance: &str, args: &[Arg]) -> String {
        let args: Vec<String> = args
            .iter()
            .map(|a| {
                let op = if a.output { "=>" } else { ":=" };
                format!("{} {op} {}", a.pin, a.value)
            })
            .collect();
        format!("{instance}({});", args.join(", "))
    }

    fn max_body_lines(&self) -> usize {
        1000
    }

    fn max_fb_depth(&self) -> usize {
        8
    }
}
