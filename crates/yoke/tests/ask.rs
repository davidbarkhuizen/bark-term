//! Runs `yoke --ask` against a server inside the test.

use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use rustix::process::{Pid, Signal, kill_process};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};

/// Answers each question with "yes", or never if it contains "wait", and
/// passes on what was sent.
fn ollama() -> (String, Receiver<String>) {
    ollama_at(TcpListener::bind("127.0.0.1:0").unwrap())
}

fn ollama_at(listener: TcpListener) -> (String, Receiver<String>) {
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
    let creates = has("make one") && !has("tool_name");
    let opens = has("which day") && !has("tool_name");
    let outside = has("ask others") && !has("tool_name");
    let calls =
        edits || creates || opens || outside || has("for ever") || has("look") && !has("tool_name");
    asked(body);
    if calls {
        let function = if outside {
            r#"{"name":"query_external_llm","arguments":{"question":"Which\nversion?"}}"#
        } else if edits {
            r#"{"name":"edit_file","arguments":{"path":"a.txt","old_text":"from","new_text":"by"}}"#
        } else if creates {
            r#"{"name":"create_file","arguments":{"path":"new/b.txt","text":"by me\n"}}"#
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
    workspace: Option<&Path>,
    options: &[&str],
) -> Child {
    let settings = folder.join("yoke");
    fs::create_dir_all(&settings).unwrap();
    // What a test wants at the top of the settings.
    let first = fs::read_to_string(folder.join("first")).unwrap_or_default();
    let text = format!("{first}\n[ollama]\naddress = \"{address}\"\nmodel = \"small\"\n");
    fs::write(settings.join("llm.toml"), text).unwrap();
    Command::new(env!("CARGO_BIN_EXE_yoke"))
        .args(["--ask", "ollama"])
        .args(workspace)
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
fn a_model_can_read_a_workspace() {
    let folder = tempfile::tempdir().unwrap();
    let workspace = folder.path().join("workspace");
    fs::create_dir(&workspace).unwrap();
    fs::write(workspace.join("a.txt"), "from the file\n").unwrap();
    let ask_with = |questions: &str, options: &[&str]| {
        let (address, sent) = ollama();
        let mut child = start_in(folder.path(), &address, "", Some(&workspace), options);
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

    let (_, errors, sent) = ask_with("make one\n", &["--edits"]);
    let shown = "[new file new/b.txt]\n+ by me\n[create_file new/b.txt, 1 line: ";
    assert!(errors.contains(shown), "{errors}");
    assert!(sent[1].contains("created new/b.txt") && !workspace.join("new").exists());

    // A toolbox that the model opened stays open.
    let (_, errors, sent) = ask_with("which day\nnext\n", &["--offer", "time"]);
    assert!(errors.contains("[open_toolbox time: "), "{errors}");
    assert!(sent[0].contains("open_toolbox") && !sent[0].contains("time_span"));
    assert_eq!(sent.len(), 3);
    for later in &sent[1..] {
        assert!(later.contains(r#""name":"time_span""#), "{later}");
    }
    let system = |body: &str| {
        let body: serde_json::Value = serde_json::from_str(body).unwrap();
        assert_eq!(body["messages"][0]["role"], "system");
        body["messages"][0]["content"].as_str().unwrap().to_owned()
    };
    let (_, _, sent) = ask_with("hello\n", &[]);
    assert!(system(&sent[0]).starts_with("You are an LLM, small, working with a user in Yoke"));
    let own = folder.path().join("own.txt");
    fs::write(&own, "be kind").unwrap();
    let (_, _, sent) = ask_with("hello\n", &["--prompt", own.to_str().unwrap()]);
    assert_eq!(system(&sent[0]), "be kind");

    let kept = fs::read_to_string(workspace.join("a.txt")).unwrap();
    assert_eq!(kept, "from the file\n");
}

#[test]
fn the_terminal_uses_the_limit_too() {
    let place = tempfile::tempdir().unwrap();
    let workspace = place.path().join("workspace");
    fs::create_dir(&workspace).unwrap();
    fs::write(workspace.join("a.txt"), "from the file\n").unwrap();
    fs::write(place.path().join("first"), "max-steps = 2").unwrap();
    let (address, sent) = ollama();
    let mut child = start_in(
        place.path(),
        &address,
        "http://127.0.0.1:1",
        Some(&workspace),
        &[],
    );
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"for ever\n")
        .unwrap();
    assert!(child.wait_with_output().unwrap().status.success());
    let sent: Vec<_> = sent.try_iter().collect();
    let last = sent.last().unwrap();
    assert_eq!(last.matches("1: from the file").count(), 2);
    assert_eq!(last.matches("error: no more tools").count(), 1);
    // The model was told once, after its first step.
    assert_eq!(
        last.matches("[yoke: you can use tools in 1 more").count(),
        1
    );
}

#[test]
fn the_terminal_keeps_the_steps_of_a_stopped_question() {
    let place = tempfile::tempdir().unwrap();
    let workspace = place.path().join("workspace");
    fs::create_dir(&workspace).unwrap();
    fs::write(workspace.join("a.txt"), "from the file\n").unwrap();
    let (address, sent) = ollama();
    let proxy = "http://127.0.0.1:1";
    let mut child = start_in(place.path(), &address, proxy, Some(&workspace), &[]);
    let mut input = child.stdin.take().unwrap();
    // It reads the file, and then waits.
    input.write_all(b"look and wait\n").unwrap();
    let body = || sent.recv_timeout(Duration::from_secs(10)).unwrap();
    body();
    assert!(body().contains("1: from the file"));
    kill_process(Pid::from_child(&child), Signal::INT).unwrap();
    input.write_all(b"next\n").unwrap();
    let next = body();
    assert!(next.contains("look and wait") && next.contains("1: from the file"));
    let note = "[yoke: you were interrupted after 1 step, as the user stopped you.";
    assert!(next.contains(note) && next.contains("next"), "{next}");
    kill_process(Pid::from_child(&child), Signal::INT).unwrap();
    drop(input);
    let output = child.wait_with_output().unwrap();
    let said = String::from_utf8(output.stderr).unwrap();
    assert!(
        said.contains("[1 step is kept for the next question]"),
        "{said}"
    );
}

#[test]
fn the_terminal_waits_for_a_server_that_is_away() {
    let folder = tempfile::tempdir().unwrap();
    // Nothing listens there for now.
    let place = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = place.local_addr().unwrap();
    drop(place);
    let mut child = start(folder.path(), &format!("http://{address}"), "");
    let mut input = child.stdin.take().unwrap();
    let mut said = BufReader::new(child.stderr.take().unwrap());
    let mut until = |text: &str| {
        let mut line = String::new();
        while !line.contains(text) {
            line.clear();
            assert!(said.read_line(&mut line).unwrap() > 0, "no {text}");
        }
    };
    input.write_all(b"one\n").unwrap();
    until("[cannot reach Ollama at");
    // A pause can be stopped as everything else.
    kill_process(Pid::from_child(&child), Signal::INT).unwrap();
    until("[stopped]");
    input.write_all(b"two\n").unwrap();
    until("Trying again in 2 s]");
    let (_, sent) = ollama_at(TcpListener::bind(address).unwrap());
    let body = sent.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(body.contains("two") && !body.contains("one"), "{body}");
    until("[5 tokens read, 1 written]");
    drop(input);
    assert!(child.wait().unwrap().success());
}

/// Answers a question for the external model, and passes it on.
fn query_proxy() -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (send, sent) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let (mut line, mut length) = (String::new(), 0);
            while reader.read_line(&mut line).unwrap() > 2 {
                if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                line.clear();
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
            send.send(body["query"].as_str().unwrap().to_owned())
                .unwrap();
            let answer = serde_json::json!({ "uuid": body["uuid"], "answer": "seven" });
            let answer = answer.to_string();
            let length = answer.len();
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\n\r\n");
            write!(stream, "{head}{answer}").unwrap();
        }
    });
    (address, sent)
}

#[test]
fn a_question_for_the_external_model_is_agreed_to_in_the_terminal() {
    let folder = tempfile::tempdir().unwrap();
    let settings = folder.path().join("yoke");
    fs::create_dir_all(&settings).unwrap();
    fs::write(folder.path().join("questions"), "ask others\n").unwrap();
    // The answers that the user types, if there is a terminal. Then what the
    // proxy gets, and what the model gets.
    let refused = "the user refused to send this question";
    for (typed, put, result) in [
        (Some("x\nw\n"), Some("Which version?"), "seven"),
        (Some("r\n"), None, refused),
        (None, None, refused),
    ] {
        let (address, sent) = ollama();
        let (proxy, questions) = query_proxy();
        let text = format!(
            "[ollama]\naddress = \"{address}\"\nmodel = \"small\"\n\
             [external-llm]\naddress = \"{proxy}\"\n"
        );
        fs::write(settings.join("llm.toml"), text).unwrap();
        // In a session of its own, so that the terminal of whoever runs this
        // test is not asked.
        let mut command = Command::new("setsid");
        let run = "exec \"$0\" --ask ollama --boxes external-llm < questions";
        let flags = if typed.is_some() {
            &["--wait", "--ctty"][..]
        } else {
            &["--wait"]
        };
        command
            .args(flags)
            .args(["sh", "-c", run, env!("CARGO_BIN_EXE_yoke")])
            .current_dir(folder.path())
            .env("XDG_CONFIG_HOME", folder.path())
            // Nothing is there, so going through it would fail.
            .env("ALL_PROXY", "http://127.0.0.1:1")
            .env("HTTP_PROXY", "http://127.0.0.1:1")
            .env_remove("NO_PROXY")
            .env_remove("no_proxy")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut terminal = None;
        if typed.is_some() {
            let outside = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
            grantpt(&outside).unwrap();
            unlockpt(&outside).unwrap();
            let name = ptsname(&outside, Vec::new()).unwrap();
            let inside = File::options()
                .read(true)
                .write(true)
                .open(name.to_str().unwrap())
                .unwrap();
            command.stdin(inside);
            terminal = Some(File::from(outside));
        } else {
            command.stdin(Stdio::null());
        }
        let child = command.spawn().unwrap();
        if let (Some(typed), Some(terminal)) = (typed, &mut terminal) {
            let mut shown = String::new();
            while !shown.contains("w sends, r refuses: ") {
                let mut bytes = [0; 1000];
                let count = terminal.read(&mut bytes).unwrap();
                shown += &String::from_utf8_lossy(&bytes[..count]);
            }
            assert!(shown.contains("Send this question to brave.ai?"), "{shown}");
            assert!(shown.contains("  Which version?"), "{shown}");
            assert!(questions.try_recv().is_err());
            terminal.write_all(typed.as_bytes()).unwrap();
        }
        let output = child.wait_with_output().unwrap();
        let errors = String::from_utf8(output.stderr).unwrap();
        assert!(output.status.success(), "{errors}");
        assert_eq!(questions.try_recv().ok().as_deref(), put);
        let sent: Vec<String> = sent.try_iter().collect();
        assert_eq!(sent.len(), 2, "{errors}");
        assert!(sent[1].contains(result), "{}", sent[1]);
    }
}
