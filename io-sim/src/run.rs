//! 情境執行器：透過 [`PlcIo`] 讀寫與等待，每次輪詢檢查恆不成立條件。

use std::fmt;
use std::time::Duration;

use crate::load::{Scenario, Step, Values};
use crate::sim::{Simulator, same};
use crate::{Value, check::coerce};

/// 與受測 PLC 的連接。錯誤是給人讀的訊息。
pub trait PlcIo {
    /// 讀一個 Tag；值的種類見 [`Value`]。
    fn read(&mut self, tag: &str) -> Result<Value, String>;
    /// 寫一個 Tag。
    fn write(&mut self, tag: &str, value: &Value) -> Result<(), String>;
    /// 等待。必須讓 [`PlcIo::now`] 前進至少這麼久，否則情境可能不會結束。
    fn sleep(&mut self, duration: Duration);
    /// 從任意固定起點起算的經過時間（單調遞增）。
    fn now(&self) -> Duration;
}

#[derive(Debug, Clone, PartialEq)]
pub enum FailureKind {
    /// `until` 超過 `timeout_ms`。
    Timeout,
    /// `expect` 不成立。
    Expect,
    /// `never` 的某組條件成立。
    Never,
    /// [`PlcIo`] 或情境引用錯誤。
    Io(String),
}

/// 情境失敗。
#[derive(Debug, Clone, PartialEq)]
pub struct Failure {
    pub scenario: String,
    /// 從 1 起算；0 表示情境開始前的初值寫入。
    pub step: usize,
    pub kind: FailureKind,
    /// 失敗條件引用的 Tag 與當時的實際值（`Io` 時為空）。
    pub actual: Vec<(String, Value)>,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "情境 `{}` 第 {} 步失敗：", self.scenario, self.step)?;
        match &self.kind {
            FailureKind::Timeout => f.write_str("until 逾時")?,
            FailureKind::Expect => f.write_str("expect 不成立")?,
            FailureKind::Never => f.write_str("never 條件成立")?,
            FailureKind::Io(message) => f.write_str(message)?,
        }
        for (i, (tag, value)) in self.actual.iter().enumerate() {
            let sep = if i == 0 { "；實際值 " } else { "、" };
            let text = match value {
                Value::Bool(b) => b.to_string(),
                Value::Int(v) => v.to_string(),
                Value::Float(v) => v.to_string(),
                Value::Text(v) => format!("`{v}`"),
            };
            write!(f, "{sep}{tag}={text}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Failure {}

type Stop = (FailureKind, Vec<(String, Value)>);

fn io_error(message: String) -> Stop {
    (FailureKind::Io(message), Vec::new())
}

/// 執行一個情境。`poll` 是輪詢間隔（小於 1 ms 視為 1 ms）。
///
/// 開始時模擬器回到初值並解除強制；PLC 端的狀態由情境自己復歸。
/// 情境應先以 [`crate::check`] 檢查過。
pub fn run_scenario(
    sim: &mut Simulator,
    io: &mut (impl PlcIo + ?Sized),
    scenario: &Scenario,
    poll: Duration,
) -> Result<(), Failure> {
    let poll = poll.max(Duration::from_millis(1));
    let fail = |step: usize, (kind, actual): Stop| Failure {
        scenario: scenario.name.clone(),
        step,
        kind,
        actual,
    };
    sim.reset(io).map_err(|e| fail(0, io_error(e)))?;
    let mut run = Run {
        sim,
        io,
        never: &scenario.never,
        poll,
    };
    for (i, step) in scenario.steps.iter().enumerate() {
        run.step(step).map_err(|stop| fail(i + 1, stop))?;
    }
    Ok(())
}

struct Run<'a, I: PlcIo + ?Sized> {
    sim: &'a mut Simulator,
    io: &'a mut I,
    never: &'a [Values],
    poll: Duration,
}

impl<I: PlcIo + ?Sized> Run<'_, I> {
    fn step(&mut self, step: &Step) -> Result<(), Stop> {
        match step {
            Step::Set(values) => {
                for (tag, value) in values {
                    self.sim.set(self.io, tag, value).map_err(io_error)?;
                }
            }
            Step::Force { unit, pin, value } => {
                self.sim
                    .force(self.io, unit, pin, value)
                    .map_err(io_error)?;
            }
            Step::Unforce { unit, pin } => {
                self.sim.unforce(self.io, unit, pin).map_err(io_error)?;
            }
            Step::Expect(values) => {
                self.poll_once()?;
                let (holds, actual) = self.evaluate(values)?;
                return if holds {
                    Ok(())
                } else {
                    Err((FailureKind::Expect, actual))
                };
            }
            Step::Until { values, timeout } => return self.wait(Some(values), *timeout),
            Step::Delay(duration) => return self.wait(None, *duration),
        }
        self.poll_once()
    }

    /// `until` 有值時等到成立或逾時；沒有值時等滿 `limit`。
    fn wait(&mut self, until: Option<&Values>, limit: Duration) -> Result<(), Stop> {
        let start = self.io.now();
        loop {
            self.poll_once()?;
            let pending = match until {
                Some(values) => match self.evaluate(values)? {
                    (true, _) => return Ok(()),
                    (false, actual) => Some(actual),
                },
                None => None,
            };
            let elapsed = self.io.now().saturating_sub(start);
            if elapsed >= limit {
                return match pending {
                    Some(actual) => Err((FailureKind::Timeout, actual)),
                    None => Ok(()),
                };
            }
            self.io.sleep(self.poll.min(limit.saturating_sub(elapsed)));
        }
    }

    /// 推進模擬器並檢查 `never`。
    fn poll_once(&mut self) -> Result<(), Stop> {
        self.sim.step(self.io).map_err(io_error)?;
        for values in self.never {
            let (holds, actual) = self.evaluate(values)?;
            if holds {
                return Err((FailureKind::Never, actual));
            }
        }
        Ok(())
    }

    /// 讀出條件引用的 Tag：`(是否全部相符, 實際值)`。
    fn evaluate(&mut self, values: &Values) -> Result<(bool, Vec<(String, Value)>), Stop> {
        let mut holds = true;
        let mut actual = Vec::new();
        for (tag, expected) in values {
            let value = self.io.read(tag).map_err(io_error)?;
            // PLC 的 bool 與情境寫的 0／1 視為相同。
            let expected = match value {
                Value::Bool(_) => coerce("bool", expected),
                _ => None,
            }
            .unwrap_or_else(|| expected.clone());
            holds &= same(&value, &expected);
            actual.push((tag.clone(), value));
        }
        Ok((holds, actual))
    }
}
