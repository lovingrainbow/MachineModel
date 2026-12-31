//! `intake` 子命令測試。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const REQ: &str = r"
requirements:
  - { id: R-001, station: 供料站, text: 缺料時暫停取料, source: 會議, status: 已確認 }
safety: { none: true, items: [] }
followups:
  - { id: F-001, question: 斷電復歸？, status: open }
";

/// 每個測試各自一個空資料夾。
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mm-intake-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("建立暫存資料夾");
    dir
}

fn write(path: &Path, content: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).expect("建立資料夾");
    std::fs::write(path, content).expect("寫入暫存檔");
}

fn intake(args: &[&str]) -> (Option<i32>, String) {
    let out: Output = Command::new(env!("CARGO_BIN_EXE_machinemodel"))
        .arg("intake")
        .args(args)
        .output()
        .expect("無法執行 machinemodel");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code(), text)
}

fn check(dir: &Path, strict: bool) -> (Option<i32>, String) {
    let dir = dir.display().to_string();
    let mut args = vec!["check", dir.as_str()];
    if strict {
        args.push("--strict");
    }
    intake(&args)
}

#[test]
fn check_warns_then_fails_when_strict() {
    let dir = temp_dir("strict");
    write(&dir.join("intake/requirements.yaml"), REQ);
    let (code, text) = check(&dir, false);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("INT3"), "{text}");
    let (code, text) = check(&dir, true);
    assert_eq!(code, Some(1), "{text}");
}

#[test]
fn check_uses_local_types() {
    let dir = temp_dir("local-types");
    write(&dir.join("intake/requirements.yaml"), REQ);
    write(
        &dir.join("intake/devices.yaml"),
        "devices:\n  - { id: DEV-001, name: 夾爪, type: my_gripper, covers: [R-001] }\n",
    );
    let (code, text) = check(&dir, false);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("INT6"), "{text}");
    let standard = include_str!("../../standards/unit-types/cylinder_double.yaml");
    write(
        &dir.join("types/my_gripper.yaml"),
        &standard.replace("id: cylinder_double", "id: my_gripper"),
    );
    let (code, text) = check(&dir, false);
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn check_io_and_format_errors() {
    let dir = temp_dir("errors");
    assert_eq!(check(&dir, false).0, Some(2), "沒有需求表");
    write(
        &dir.join("intake/requirements.yaml"),
        &format!("{REQ}extra: 1\n"),
    );
    let (code, text) = check(&dir, false);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("PARSE"), "{text}");
    write(&dir.join("intake/requirements.yaml"), REQ);
    std::fs::create_dir_all(dir.join("intake/devices.yaml")).unwrap();
    assert_eq!(check(&dir, false).0, Some(2), "裝置清單讀不到");
}

#[cfg(unix)]
mod draft {
    use super::*;

    const GOOD: &str = r#"{"requirements":[{"id":"R-001","station":"s","text":"t","source":"x","status":"已確認"}],"safety":{"none":true,"items":[]},"followups":[]}"#;

    /// 假的起草程式：用 `/bin/sh <腳本>` 執行，避免剛寫入的執行檔忙碌中。
    fn executor(dir: &Path, body: &str) -> String {
        let path = dir.join("fake.sh");
        write(&path, body);
        path.display().to_string()
    }

    fn draft(dir: &Path, script: &str, extra: &[&str]) -> (Option<i32>, String) {
        let input = dir.join("input.txt");
        write(&input, "缺料時要停");
        let input = input.display().to_string();
        let out = dir.join("machine").display().to_string();
        let mut args = vec![
            "draft",
            "--input",
            &input,
            "--executor",
            "/bin/sh",
            "--executor-arg",
            script,
            "--out",
            &out,
        ];
        for a in extra {
            args.extend(["--executor-arg", a]);
        }
        intake(&args)
    }

    fn draft_path(dir: &Path) -> PathBuf {
        dir.join("machine/intake/requirements.draft.yaml")
    }

    #[test]
    fn writes_draft_with_forced_status() {
        let dir = temp_dir("draft-ok");
        let seen = dir.join("seen");
        let script = executor(
            &dir,
            &format!(
                "cat > '{0}.stdin'\nprintf '%s\\n' \"$@\" > '{0}.args'\ncat <<'JSON'\n{GOOD}\nJSON\n",
                seen.display()
            ),
        );
        let requirements = dir.join("machine/intake/requirements.yaml");
        write(&requirements, REQ);
        let (code, text) = draft(&dir, &script, &["--model", "a b;$(x)"]);
        assert_eq!(code, Some(0), "{text}");
        let yaml = std::fs::read_to_string(draft_path(&dir)).unwrap();
        assert!(yaml.contains("status: 待確認"), "{yaml}");
        assert!(!yaml.contains("已確認"), "{yaml}");
        assert_eq!(std::fs::read_to_string(&requirements).unwrap(), REQ);
        let stdin = std::fs::read_to_string(dir.join("seen.stdin")).unwrap();
        assert!(stdin.contains("\"task\":\"requirements\""), "{stdin}");
        assert!(stdin.contains("缺料時要停"), "{stdin}");
        let args = std::fs::read_to_string(dir.join("seen.args")).unwrap();
        assert_eq!(args, "--model\na b;$(x)\n", "引數不經 shell");
    }

    #[test]
    fn never_overwrites_existing_draft() {
        let dir = temp_dir("draft-exists");
        let marker = dir.join("ran");
        let script = executor(
            &dir,
            &format!("touch '{}'\necho '{GOOD}'\n", marker.display()),
        );
        write(&draft_path(&dir), "舊草稿");
        let (code, text) = draft(&dir, &script, &[]);
        assert_eq!(code, Some(2), "{text}");
        assert_eq!(std::fs::read_to_string(draft_path(&dir)).unwrap(), "舊草稿");
        assert!(!marker.exists(), "不該呼叫起草程式");
    }

    #[test]
    fn failures_write_nothing() {
        for (name, body, expected, word) in [
            ("exit", format!("echo '{GOOD}'\nexit 3\n"), 2, "起草程式"),
            ("garbage", "echo nonsense\n".to_owned(), 1, "PARSE"),
            (
                "rules",
                r#"echo '{"requirements":[{"id":"R-001","station":"s","text":"t","source":""}],"safety":{"none":false,"items":[]}}'"#.to_owned(),
                1,
                "INT2",
            ),
        ] {
            let dir = temp_dir(&format!("draft-{name}"));
            let script = executor(&dir, &body);
            let (code, text) = draft(&dir, &script, &[]);
            assert_eq!(code, Some(expected), "{name}: {text}");
            assert!(text.contains(word), "{name}: {text}");
            assert!(!dir.join("machine").exists(), "{name}");
        }
    }

    #[test]
    fn missing_program_or_input_is_exit_2() {
        let dir = temp_dir("draft-missing");
        let out = dir.join("machine").display().to_string();
        let input = dir.join("input.txt");
        write(&input, "x");
        let input = input.display().to_string();
        let missing = dir.join("nope").display().to_string();
        for (input, program) in [(&input, &missing), (&missing, &input)] {
            let (code, text) = intake(&[
                "draft",
                "--input",
                input,
                "--executor",
                program,
                "--out",
                &out,
            ]);
            assert_eq!(code, Some(2), "{text}");
        }
        assert!(!dir.join("machine").exists());
        assert_eq!(
            intake(&["draft", "--input", &input, "--out", &out]).0,
            Some(2)
        );
    }

    #[test]
    fn large_input_does_not_deadlock() {
        let dir = temp_dir("draft-large");
        // 先寫滿 stdout 再讀 stdin。
        let script = executor(
            &dir,
            "head -c 300000 /dev/zero | tr '\\0' ' '\ncat >/dev/null\ncat \"$1\"\n",
        );
        let answer = dir.join("answer.json");
        write(&answer, GOOD);
        let input = dir.join("input.txt");
        write(&input, &"很長的逐字稿\n".repeat(50_000));
        let (code, text) = intake(&[
            "draft",
            "--input",
            &input.display().to_string(),
            "--executor",
            "/bin/sh",
            "--executor-arg",
            &script,
            "--executor-arg",
            &answer.display().to_string(),
            "--out",
            &dir.join("machine").display().to_string(),
        ]);
        assert_eq!(code, Some(0), "{text}");
    }
}
