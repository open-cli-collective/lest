//! End-to-end tests of the `lest` binary: selecting and running several
//! flows, and the machine-readable outputs CI reads.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const PASSES: &str = r#"apiVersion: lest/v1
id: passes
name: Passes
tags: [smoke]
steps:
  - id: ok
    run: "true"
"#;

const FAILS: &str = r#"apiVersion: lest/v1
id: fails
name: Fails
tags: [smoke]
steps:
  - id: boom
    run: echo "it broke | badly" >&2; exit 1
"#;

const NEEDS_INPUT: &str = r#"apiVersion: lest/v1
id: needs-input
name: Needs input
inputs:
  - name: who
    required: true
steps:
  - id: greet
    run: echo "hello $who"
"#;

struct Project {
    dir: tempfile::TempDir,
}

impl Project {
    fn new() -> Project {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("lest.yaml"), "name: t\nflows: [flows]\n").unwrap();
        std::fs::create_dir(dir.path().join("flows")).unwrap();
        for (name, body) in [("passes", PASSES), ("fails", FAILS), ("needs-input", NEEDS_INPUT)] {
            std::fs::write(dir.path().join("flows").join(format!("{name}.lest.yaml")), body).unwrap();
        }
        Project { dir }
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    fn cmd(&self, args: &[&str]) -> Command {
        let state = self.path(".state");
        let mut c = Command::new(env!("CARGO_BIN_EXE_lest"));
        c.args(args)
            .current_dir(self.root())
            .env("LEST_DATA_DIR", state.join("data"))
            .env("LEST_CONFIG_DIR", state.join("config"))
            .env("LEST_LOCK_DIR", state.join("locks"))
            .env("NO_COLOR", "1")
            .env_remove("GITHUB_STEP_SUMMARY")
            .stdin(Stdio::null());
        c
    }

    fn run(&self, args: &[&str]) -> Output {
        self.cmd(args).output().unwrap()
    }

    fn git(&self, args: &[&str]) {
        let ok = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .current_dir(self.root())
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "git {args:?}");
    }
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn code(o: &Output) -> i32 {
    o.status.code().unwrap()
}

#[test]
fn several_flows_write_one_report_each_and_exit_with_the_worst() {
    let p = Project::new();
    let summary = p.path("summary.md");
    let o = p
        .cmd(&["run", "passes", "fails", "-o", "reports", "--junit", "junit.xml"])
        .env("GITHUB_STEP_SUMMARY", &summary)
        .output()
        .unwrap();
    assert_eq!(code(&o), 1, "{}", String::from_utf8_lossy(&o.stderr));
    let out = stdout(&o);
    assert!(out.contains("FLOW"), "summary table: {out}");
    assert!(out.contains("fails") && out.contains("boom"), "{out}");

    for flow in ["passes", "fails"] {
        let report: serde_json::Value =
            serde_json::from_slice(&std::fs::read(p.path(&format!("reports/{flow}.json"))).unwrap()).unwrap();
        assert_eq!(report["flowId"], flow);
    }
    let junit = std::fs::read_to_string(p.path("junit.xml")).unwrap();
    assert!(junit.contains("<testsuites>"));
    assert_eq!(junit.matches("<testsuite ").count(), 2);
    assert!(junit.contains("<failure"));

    let md = std::fs::read_to_string(&summary).unwrap();
    assert!(md.starts_with("### Lest: 1 passed, 1 failed"), "{md}");
    assert!(md.contains("| `fails` | failed |"), "{md}");
    assert!(md.contains("`boom`"), "{md}");
    assert!(md.contains(r"it broke \| badly"), "a pipe in a headline stays in its cell: {md}");
    assert_eq!(md.lines().filter(|l| l.starts_with("| `")).count(), 2, "{md}");
}

#[test]
fn a_run_that_could_not_start_outranks_a_failure() {
    let p = Project::new();
    // needs-input errors (a required input is missing), fails fails.
    let o = p.run(&["run", "fails", "needs-input"]);
    assert_eq!(code(&o), 3, "{}", stdout(&o));
}

#[test]
fn a_tag_selects_its_flows_and_they_can_run_in_parallel() {
    let p = Project::new();
    let o = p.run(&["run", "--tag", "smoke", "--max-parallel", "2", "-o", "reports"]);
    assert_eq!(code(&o), 1);
    assert!(p.path("reports/passes.json").is_file());
    assert!(p.path("reports/fails.json").is_file());
    assert!(!p.path("reports/needs-input.json").exists());
}

#[test]
fn selection_mistakes_fail_before_anything_runs() {
    let p = Project::new();
    assert_eq!(code(&p.run(&["run"])), 2);
    assert_eq!(code(&p.run(&["run", "--tag", "nope"])), 4);
    assert_eq!(code(&p.run(&["run", "passes", "missing"])), 4);
    assert_eq!(code(&p.run(&["run", "passes", "fails", "--from", "ok"])), 2);
    assert_eq!(code(&p.run(&["run", "passes", "fails", "--input", "who=x"])), 2);
    assert!(
        !p.path(".state/data/runs").exists() || std::fs::read_dir(p.path(".state/data/runs")).unwrap().next().is_none()
    );
}

#[test]
fn each_flow_gets_only_the_inputs_it_declares() {
    let p = Project::new();
    let o = p.run(&["run", "passes", "needs-input", "--input", "who=world"]);
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
}

#[test]
fn one_named_flow_keeps_file_outputs() {
    let p = Project::new();
    let o = p.run(&["run", "passes", "-o", "report.json", "--junit", "junit.xml"]);
    assert_eq!(code(&o), 0);
    let report: serde_json::Value = serde_json::from_slice(&std::fs::read(p.path("report.json")).unwrap()).unwrap();
    assert_eq!(report["result"], "passed");
    let junit = std::fs::read_to_string(p.path("junit.xml")).unwrap();
    assert!(!junit.contains("<testsuites>") && junit.contains("<testsuite "));
}

#[test]
fn list_prints_json_for_a_matrix() {
    let p = Project::new();
    let o = p.run(&["list", "--tag", "smoke", "--json"]);
    assert_eq!(code(&o), 0);
    let out = stdout(&o);
    assert_eq!(out.trim().lines().count(), 1, "one line for GITHUB_OUTPUT");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let ids: Vec<&str> = v.as_array().unwrap().iter().map(|f| f["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["fails", "passes"]);
    assert_eq!(v[0]["tags"][0], "smoke");
}

#[test]
fn affected_selects_changed_flows_as_json_and_for_run() {
    let p = Project::new();
    p.git(&["init", "-q"]);
    p.git(&["add", "lest.yaml", "flows"]);
    p.git(&["commit", "-q", "-m", "init"]);

    let o = p.run(&["run", "--affected", "HEAD"]);
    assert_eq!(code(&o), 0, "nothing changed, nothing to run");

    std::fs::write(p.path("flows/passes.lest.yaml"), PASSES.replace("name: Passes", "name: Still passes")).unwrap();
    let o = p.run(&["affected", "--base", "HEAD", "--json"]);
    assert_eq!(code(&o), 0);
    let v: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert_eq!(v[0]["id"], "passes");
    assert!(v[0]["reasons"].as_array().is_some_and(|r| !r.is_empty()));

    let o = p.run(&["run", "--affected", "HEAD", "-o", "reports"]);
    assert_eq!(code(&o), 0);
    assert!(p.path("reports/passes.json").is_file());
    assert!(!p.path("reports/fails.json").exists());
}

#[test]
fn a_cleanup_replay_keeps_secrets_out_of_the_report() {
    let p = Project::new();
    std::fs::write(p.path("lest.yaml"), "name: t\nflows: [flows]\nsecrets: { backends: [{ env: {} }] }\n").unwrap();
    let flow = r#"apiVersion: lest/v1
id: cleans-up
name: Cleans up
secrets: [token, on_disk]
steps:
  - id: make
    run: printf %s "$VALUE" > on-disk.txt
    env: { VALUE: "${{ secrets.on_disk }}" }
    cleanup:
      run: echo "token=$TOKEN undeclared=$LEST_SECRET_UNDECLARED"; cat on-disk.txt
      env: { TOKEN: "${{ secrets.token }}" }
      policy: manual
"#;
    // Outside the project's flow roots, so only a path names it.
    std::fs::create_dir(p.path("elsewhere")).unwrap();
    std::fs::write(p.path("elsewhere/cleans-up.lest.yaml"), flow).unwrap();
    let values = ["dummy-cleanup-env-7c1f", "dummy-on-disk-93ab", "dummy-undeclared-5e20"];
    let lest = |args: &[&str]| {
        let o = p
            .cmd(args)
            .env("LEST_SECRET_TOKEN", values[0])
            .env("LEST_SECRET_ON_DISK", values[1])
            .env("LEST_SECRET_UNDECLARED", values[2])
            .output()
            .unwrap();
        assert_eq!(code(&o), 0, "{args:?}: {}", stderr(&o));
        format!("{}{}", stdout(&o), stderr(&o))
    };
    lest(&["run", "elsewhere/cleans-up.lest.yaml"]);
    let mut seen = lest(&["cleanup", "--flow", "cleans-up", "--force"]);
    lest(&["runs", "get", "--flow", "cleans-up", "-o", "report.json"]);
    let report = std::fs::read_to_string(p.path("report.json")).unwrap();
    seen.push_str(&report);

    let report: serde_json::Value = serde_json::from_str(&report).unwrap();
    assert_eq!(report["cleanups"][0]["status"], "passed");
    let output = report["cleanups"][0]["output"].as_str().unwrap();
    assert_eq!(output, "token=[redacted:token] undeclared=\n[redacted:on_disk]");
    for v in values {
        assert!(!seen.contains(v), "{v} in: {seen}");
    }

    lest(&["run", "elsewhere/cleans-up.lest.yaml", "-o", "second.json"]);
    let second: serde_json::Value = serde_json::from_slice(&std::fs::read(p.path("second.json")).unwrap()).unwrap();
    std::fs::remove_file(p.path("elsewhere/cleans-up.lest.yaml")).unwrap();
    let printed = lest(&["cleanup", second["runId"].as_str().unwrap(), "--force"]);
    assert!(printed.contains("may hold secrets that are not redacted"), "{printed}");
}

#[cfg(unix)]
mod ui {
    use std::io::{BufRead, Read, Write};
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    /// A `lest ui` process, stopped when dropped.
    struct Ui(std::process::Child);

    impl Drop for Ui {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// The HTTP status of a GET of `url`.
    fn get_status(url: &str) -> String {
        let (host, path) = url.strip_prefix("http://").unwrap().split_once('/').unwrap();
        let mut conn = std::net::TcpStream::connect(host).unwrap();
        conn.set_read_timeout(Some(std::time::Duration::from_secs(60))).unwrap();
        write!(conn, "GET /{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").unwrap();
        let mut answer = String::new();
        conn.read_to_string(&mut answer).unwrap();
        answer.split(' ').nth(1).unwrap().to_string()
    }

    /// Runs `lest ui` with a stand-in for the system's browser opener. Returns
    /// what it printed and the URL it gave the opener.
    fn run(p: &Project, args: &[&str], opener_exit: u8) -> (String, Option<String>) {
        let bin = p.path("bin");
        let opened = p.path("opened");
        std::fs::create_dir(&bin).unwrap();
        for name in ["open", "xdg-open"] {
            let script = bin.join(name);
            std::fs::write(&script, format!("#!/bin/sh\nprintf %s \"$1\" > \"$OPENED\"\nexit {opener_exit}\n"))
                .unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        let mut cmd = p.cmd(&[&["ui"], args].concat());
        cmd.env("PATH", path).env("OPENED", &opened).stdout(Stdio::null()).stderr(Stdio::piped());
        let mut ui = Ui(cmd.spawn().unwrap());
        let mut err = std::io::BufReader::new(ui.0.stderr.take().unwrap());
        let mut printed = String::new();
        err.read_line(&mut printed).unwrap();
        let url = printed.trim().strip_prefix("lest ui: ").unwrap().to_string();
        // The server answers only once everything is printed.
        let expected = if url.contains("?token=") { "303" } else { "401" };
        assert_eq!(get_status(&url), expected, "{url}");
        let opened = std::fs::read_to_string(&opened).ok();
        if let Some(u) = &opened {
            assert_eq!(get_status(u), "303", "the opener's URL signs in");
        }
        drop(ui);
        err.read_to_string(&mut printed).unwrap();
        (printed, opened)
    }

    #[test]
    fn prints_its_token_only_when_the_user_has_to_open_the_address() {
        let (printed, opened) = run(&Project::new(), &[], 0);
        let opened = opened.expect("a browser was opened");
        let (address, token) = opened.split_once("?token=").unwrap();
        assert!(printed.contains(address), "{printed}");
        assert!(!printed.contains(token), "{printed}");

        let (printed, opened) = run(&Project::new(), &["--no-browser"], 0);
        assert_eq!(opened, None);
        let url = printed.lines().next().unwrap().strip_prefix("lest ui: ").unwrap();
        assert!(url.contains("?token="), "{printed}");

        let (printed, opened) = run(&Project::new(), &[], 3);
        assert!(printed.contains(&opened.unwrap()), "the opener failed: {printed}");
    }
}
