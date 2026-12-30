//! Runs `yoke --ask` against a server inside the test.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use rustix::process::{Pid, Signal, kill_process};

/// Answers each question with "yes", or never if it contains "wait", and
/// passes on what was sent.
fn ollama() -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (send, sent) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let send = send.clone();
            thread::spawn(move || answer(stream.unwrap(), |body| drop(send.send(body))));
        }
    });
    (address, sent)
}

fn answer(mut stream: TcpStream, asked: impl Fn(String)) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let (mut line, mut length) = (String::new(), 0);
    let mut heading = String::new();
    reader.read_line(&mut heading).unwrap();
    while reader.read_line(&mut line).unwrap() > 2 {
        let lower = line.to_lowercase();
        if let Some(value) = lower.strip_prefix("content-length:") {
            length = value.trim().parse().unwrap();
        }
        line.clear();
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    let body = String::from_utf8(body).unwrap();
    // The system prompt has words that mean something here.
    let mut dialog: serde_json::Value = serde_json::from_str(&body).unwrap();
    if let Some(messages) = dialog["messages"].as_array_mut() {
        messages.retain(|message| message["role"] != "system");
    }
    let dialog = dialog.to_string();
    let has = |text| dialog.contains(text);
    let wait = has("wait");
    // What the model can do. This is not a question.
    if !heading.starts_with("POST /api/chat ") {
        let shown = r#"{"capabilities":["tools"],"serving_context_length":100000}"#;
        let length = shown.len();
        let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\n\r\n{shown}"
        );
        return;
    }
    let edits = has("change it") && !has("tool_name");
    let opens = has("which day") && !has("tool_name");
    let calls = edits || opens || has("for ever") || has("look") && !has("tool_name");
    asked(body);
    if calls {
        let function = if edits {
            r#"{"name":"edit_file","arguments":{"path":"a.txt","old_text":"from","new_text":"by"}}"#
        } else if opens {
            r#"{"name":"open_toolbox","arguments":{"name":"time"}}"#
        } else {
            r#"{"name":"read_file","arguments":{"path":"a.txt"}}"#
        };
        let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n\
             {{\"message\":{{\"thinking\":\"hm\",\"tool_calls\":[{{\"function\":{function}}}]}}}}\n\
             {{\"done\":true,\"done_reason\":\"stop\"}}\n"
        );
        return;
    }
    if wait {
        let _ = reader.read(&mut [0]);
        return;
    }
    let reply = "{\"message\":{\"content\":\"yes\\u001b[2J\"}}\n\
        {\"done\":true,\"done_reason\":\"stop\",\"prompt_eval_count\":5,\"eval_count\":1}\n";
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{reply}"
    );
}

fn start(folder: &Path, address: &str, proxy: &str) -> Child {
    start_in(folder, address, proxy, None, &[])
}

fn start_in(
    folder: &Path,
    address: &str,
    proxy: &str,
    project: Option<&Path>,
    options: &[&str],
) -> Child {
    let settings = folder.join("yoke");
    fs::create_dir_all(&settings).unwrap();
    let text = format!("[ollama]\naddress = \"{address}\"\nmodel = \"small\"\n");
    fs::write(settings.join("llm.toml"), text).unwrap();
    Command::new(env!("CARGO_BIN_EXE_yoke"))
        .args(["--ask", "ollama"])
        .args(project)
        .args(options)
        .env("XDG_CONFIG_HOME", folder)
        .env("ALL_PROXY", proxy)
        .env("HTTP_PROXY", proxy)
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

#[test]
fn each_line_is_asked_in_one_dialog() {
    let folder = tempfile::tempdir().unwrap();
    let (address, sent) = ollama();
    let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
    proxy.set_nonblocking(true).unwrap();
    let at = format!("http://{}", proxy.local_addr().unwrap());
    let mut child = start(folder.path(), &address, &at);
    let mut input = child.stdin.take().unwrap();
    input.write_all(b"first\n\nsecond\n").unwrap();
    drop(input);
    let output = child.wait_with_output().unwrap();
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{errors}");
    // What a model writes cannot control the terminal.
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "yes␛[2J\n".repeat(2)
    );
    assert!(errors.contains("5 tokens read, 1 written"), "{errors}");
    assert!(!sent.recv().unwrap().contains("second"));
    let second = sent.recv().unwrap();
    assert!(
        second.contains("first") && second.contains("assistant"),
        "{second}"
    );
    // A local dialog does not go through the proxy.
    assert!(proxy.accept().is_err());
}

#[test]
fn an_interrupt_stops_the_reply_and_not_the_dialog() {
    let folder = tempfile::tempdir().unwrap();
    let (address, sent) = ollama();
    let mut child = start(folder.path(), &address, "");
    let mut input = child.stdin.take().unwrap();
    input.write_all(b"please wait\n").unwrap();
    let body = sent.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(body.contains("please wait"));
    kill_process(Pid::from_child(&child), Signal::INT).unwrap();
    input.write_all(b"next\n").unwrap();
    // The question that was stopped is not sent again.
    let body = sent.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(
        body.contains("next") && !body.contains("please wait"),
        "{body}"
    );
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("[stopped]")
    );
}

#[test]
fn a_model_can_read_a_project() {
    let folder = tempfile::tempdir().unwrap();
    let project = folder.path().join("project");
    fs::create_dir(&project).unwrap();
    fs::write(project.join("a.txt"), "from the file\n").unwrap();
    let ask_with = |questions: &str, options: &[&str]| {
        let (address, sent) = ollama();
        let mut child = start_in(folder.path(), &address, "", Some(&project), options);
        let mut input = child.stdin.take().unwrap();
        input.write_all(questions.as_bytes()).unwrap();
        drop(input);
        let output = child.wait_with_output().unwrap();
        let errors = String::from_utf8(output.stderr).unwrap();
        assert!(output.status.success(), "{errors}");
        let sent: Vec<String> = sent.try_iter().collect();
        (String::from_utf8(output.stdout).unwrap(), errors, sent)
    };
    let ask = |questions| ask_with(questions, &[]);
    let (reply, errors, sent) = ask("look\nagain\n");
    assert!(reply.contains("yes"), "{reply}");
    assert!(
        errors.contains("[read_file a.txt: 17 characters]"),
        "{errors}"
    );
    // The question, the result, and then the next question with all of it.
    assert_eq!(sent.len(), 3);
    assert!(sent[0].contains("search_files") && !sent[0].contains("from the file"));
    for later in &sent[1..] {
        assert!(
            later.contains(r#""content":"1: from the file\n""#),
            "{later}"
        );
        assert!(later.contains(r#""thinking":"hm""#), "{later}");
    }

    // It would never end by itself.
    let (_, errors, sent) = ask("for ever\n");
    assert_eq!(sent.len(), 22);
    let results = |body: &str, text: &str| body.matches(text).count();
    assert_eq!(results(&sent[21], "1: from the file"), 20);
    assert_eq!(results(&sent[21], "error: no more tools"), 1);
    assert!(
        errors.contains("stopped as it still wanted tools"),
        "{errors}"
    );

    // It can change files only if that is allowed, and then only here.
    let (_, errors, sent) = ask("change it\n");
    assert!(errors.contains("no tool named edit_file"), "{errors}");
    assert!(!sent[0].contains("edit_file"));
    let (_, errors, sent) = ask_with("change it\nlook\n", &["--edits"]);
    let shown = "[change in a.txt:1]\n- from the file\n+ by the file\n";
    assert!(errors.contains(shown), "{errors}");
    assert!(sent[0].contains("edit_file") && sent[1].contains("changed a.txt at line 1"));

    // A toolbox that the model opened stays open, and the prompt is the same.
    let (_, errors, sent) = ask_with("which day\nnext\n", &["--offer", "time"]);
    assert!(errors.contains("[open_toolbox time: "), "{errors}");
    assert!(sent[0].contains("open_toolbox") && !sent[0].contains("time_span"));
    let system = |body: &str| {
        let body: serde_json::Value = serde_json::from_str(body).unwrap();
        assert_eq!(body["messages"][0]["role"], "system");
        body["messages"][0]["content"].as_str().unwrap().to_owned()
    };
    assert_eq!(sent.len(), 3);
    for later in &sent[1..] {
        assert!(later.contains(r#""name":"time_span""#), "{later}");
        assert_eq!(system(later), system(&sent[0]));
    }
    let (_, _, sent) = ask_with("hello\n", &["--no-prompt"]);
    assert!(!sent[0].contains(r#""role":"system""#));
    let own = folder.path().join("own.txt");
    fs::write(&own, "be kind").unwrap();
    let (_, _, sent) = ask_with("hello\n", &["--prompt", own.to_str().unwrap()]);
    assert_eq!(system(&sent[0]), "be kind");

    let kept = fs::read_to_string(project.join("a.txt")).unwrap();
    assert_eq!(kept, "from the file\n");
}
