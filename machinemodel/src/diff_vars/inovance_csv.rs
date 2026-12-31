//! Inovance `AutoShop` 全域變數匯出（CSV）的讀取：Big5 或 UTF-8、逗號分隔、可加引號。

/// 比對用到的欄位（依表頭名稱取欄，其餘欄位忽略）。
const NAME: &str = "變數名";
const TYPE: &str = "資料類型";
const RETAIN: &str = "掉電保持";
const ADDRESS: &str = "軟元件位址";

/// `AutoShop` 資料類型 → 模型標量詞彙。不在表內的型別回報為未知，不猜測。
///
/// 對照沿用 v1 的 `inovance_csv` 讀取器；只有 `BOOL` 有實際匯出樣本，其餘未經實機驗證。
const TYPES: [(&str, &str); 12] = [
    ("BOOL", "bool"),
    ("INT", "int16"),
    ("UINT", "uint16"),
    ("WORD", "uint16"),
    ("DINT", "int32"),
    ("UDINT", "uint32"),
    ("DWORD", "uint32"),
    ("LINT", "int64"),
    ("ULINT", "uint64"),
    ("LWORD", "uint64"),
    ("REAL", "float32"),
    ("LREAL", "float64"),
];

/// 匯出檔的一列。
#[derive(Debug)]
pub struct Row {
    pub line: usize,
    pub name: String,
    pub ty: String,
    pub retain: String,
    pub address: String,
}

pub fn scalar_of(native: &str) -> Option<&'static str> {
    TYPES.iter().find(|(n, _)| *n == native).map(|(_, s)| *s)
}

/// `保持`／`不保持`；其他值回 `None`。
pub fn retain_of(text: &str) -> Option<bool> {
    match text {
        "保持" => Some(true),
        "不保持" => Some(false),
        _ => None,
    }
}

/// 合法 UTF-8（可帶 BOM）照 UTF-8 讀，否則必須是完整合法的 Big5。
fn decode(bytes: &[u8]) -> Result<String, String> {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Ok(text.strip_prefix('\u{feff}').unwrap_or(text).to_owned());
    }
    encoding_rs::BIG5
        .decode_without_bom_handling_and_without_replacement(bytes)
        .map(std::borrow::Cow::into_owned)
        .ok_or_else(|| "不是有效的 UTF-8 或 Big5 文字".to_owned())
}

/// 切成 `(起始行號, 欄位)`；略過空行。引號規則同 RFC 4180。
fn records(text: &str) -> Result<Vec<(usize, Vec<String>)>, String> {
    let mut out = Vec::new();
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let (mut line, mut start) = (1, 1);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\n' {
            line += 1;
        }
        if quoted {
            if c != '"' {
                field.push(c);
            } else if chars.peek() == Some(&'"') {
                chars.next();
                field.push('"');
            } else {
                quoted = false;
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => quoted = true,
            ',' => fields.push(std::mem::take(&mut field)),
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' => {
                fields.push(std::mem::take(&mut field));
                push_record(&mut out, start, &mut fields);
                start = line;
            }
            _ => field.push(c),
        }
    }
    if quoted {
        return Err(format!("第 {start} 行：引號沒有結束"));
    }
    fields.push(field);
    push_record(&mut out, start, &mut fields);
    Ok(out)
}

fn push_record(out: &mut Vec<(usize, Vec<String>)>, line: usize, fields: &mut Vec<String>) {
    let record = std::mem::take(fields);
    if record.len() > 1 || record.first().is_some_and(|f| !f.is_empty()) {
        out.push((line, record));
    }
}

/// 讀取匯出檔。表頭不符、欄位數不符或變數名為空都整份失敗。
pub fn read(bytes: &[u8]) -> Result<Vec<Row>, String> {
    let mut records = records(&decode(bytes)?)?.into_iter();
    let Some((_, header)) = records.next() else {
        return Err("檔案是空的，缺少表頭".to_owned());
    };
    let column = |name: &str| {
        header
            .iter()
            .position(|h| h.trim() == name)
            .ok_or_else(|| format!("表頭缺少欄位 `{name}`（不是 AutoShop 全域變數匯出檔？）"))
    };
    let columns = [
        column(NAME)?,
        column(TYPE)?,
        column(RETAIN)?,
        column(ADDRESS)?,
    ];
    records
        .map(|(line, fields)| {
            if fields.len() != header.len() {
                return Err(format!(
                    "第 {line} 行：欄位數是 {}，必須是 {}",
                    fields.len(),
                    header.len()
                ));
            }
            let [name, ty, retain, address] = columns.map(|i| fields[i].trim().to_owned());
            if name.is_empty() {
                return Err(format!("第 {line} 行：變數名為空"));
            }
            Ok(Row {
                line,
                name,
                ty,
                retain,
                address,
            })
        })
        .collect()
}
