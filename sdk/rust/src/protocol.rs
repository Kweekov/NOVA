//! Shared framing and lifecycle for the example mods. stdout is exclusively JSON Lines.
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Write},
    thread,
    time::Duration,
};

const MAX_LINE: usize = 64 * 1024;

pub trait Mod {
    fn handle(&mut self, event: &Value) -> Vec<Value>;
}

fn write(message: &Value) -> io::Result<()> {
    let bytes = serde_json::to_vec(message)?;
    if bytes.len() >= MAX_LINE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Oversized output",
        ));
    }
    let mut out = io::stdout().lock();
    out.write_all(&bytes)?;
    out.write_all(b"\n")?;
    out.flush()
}

pub fn run(make: impl FnOnce(&Value) -> Option<Box<dyn Mod>>) -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut line = String::new();
    if input.read_line(&mut line)? == 0 {
        return Ok(());
    }
    let event: Value = serde_json::from_str(&line)?;
    if event["type"] != "init" || event["api"] != 1 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected NOVA init, API 1",
        ));
    }
    let Some(mut app) = make(&event) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Unknown mod kind",
        ));
    };
    write(&json!({"type":"ready"}))?;
    thread::spawn(|| {
        loop {
            thread::sleep(Duration::from_secs(3));
            if write(&json!({"type":"ping"})).is_err() {
                break;
            }
        }
    });
    let mut last_view = Value::Null;
    let mut event = event;
    loop {
        if event["type"] == "shutdown" {
            break;
        }
        for message in app.handle(&event) {
            if message["type"] == "view" {
                if last_view == message {
                    continue;
                }
                write(&message)?;
                last_view = message;
            } else {
                write(&message)?;
            }
        }
        line.clear();
        if input.read_line(&mut line)? == 0 {
            break;
        }
        if line.len() > MAX_LINE {
            break;
        }
        event = serde_json::from_str(&line)?;
    }
    Ok(())
}

pub fn buttons(keys: &[(&str, &str)]) -> Value {
    let items: Vec<_> = keys
        .iter()
        .map(|(key, label)| json!({"key":key,"label":label}))
        .collect();
    json!({"type":"buttons","items":items})
}

pub fn label(kind: &str, text: &str) -> Value {
    json!({"type":kind,"text":text})
}

pub fn command(name: &str, value: Value) -> Value {
    json!({"type":"command","name":name,"value":value})
}

pub fn text<'a>(event: &'a Value, key: &str, fallback: &'a str) -> &'a str {
    event[key]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback)
}

pub fn shortened(text: &str, length: usize) -> String {
    let mut chars = text.chars().filter(|x| !x.is_control());
    let mut result: String = chars.by_ref().take(length).collect();
    if chars.next().is_some() {
        result.pop();
        result.push('…');
    }
    result
}
