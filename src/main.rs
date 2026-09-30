use core::fmt;
use std::env;
use std::error::Error;
use std::fs::{File, OpenOptions, create_dir_all};
use std::io::Read;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Debug)]
enum BrainError {
    FailedToFindConfigDir,
    MissingOperation,
    UnknownOperation,
    MissingOpenBrace,
    MissingClosingBrace,
    MissingTitle,
}

impl fmt::Display for BrainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let msg = match self {
            BrainError::FailedToFindConfigDir => "failed to find config dir",
            BrainError::MissingOperation => "missing operation",
            BrainError::UnknownOperation => "unknown operation",
            BrainError::MissingOpenBrace => "missing open brace",
            BrainError::MissingClosingBrace => "missing closing brace",
            BrainError::MissingTitle => "missing title",
        };
        write!(f, "{msg}")
    }
}

impl Error for BrainError {}

struct Config {
    entries_str: String,
    config_file: PathBuf,
}

impl Config {
    fn new() -> Result<Self, Box<dyn Error>> {
        let config_dir = dirs::config_dir()
            .ok_or(BrainError::FailedToFindConfigDir)?
            .join("brain");

        create_dir_all(&config_dir)?;

        let entry_file = config_dir.join("entries.txt");

        let mut data = String::new();
        if !entry_file.exists() {
            let _ = File::create(&entry_file)?;
        } else {
            let mut file = File::open(&entry_file)?;
            file.read_to_string(&mut data)?;
        }

        Ok(Config {
            entries_str: data,
            config_file: entry_file,
        })
    }
}

#[derive(Clone, Copy)]
enum Active {
    Entry,
    Tags,
    Links,
    Text,
}

#[derive(Debug)]
struct Entry {
    title: String,
    tags: Vec<String>,
    links: Vec<String>,
    text: String,
}

impl fmt::Display for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "[{}]", self.title)?;
        writeln!(f, "({})", self.tags.join(", "))?;
        writeln!(f, "({})", self.links.join(", "))?;
        writeln!(f, "\"{}\"", self.text)
    }
}

fn parse_entries(input: &str) -> Result<Vec<Entry>, BrainError> {
    let mut entries = Vec::new();
    let mut remaining = input;

    while !remaining.trim().is_empty() {
        let (entry, rest) = parse_entry(remaining)?;
        entries.push(entry);
        remaining = rest;
    }
    Ok(entries)
}

fn parse_entry(input: &str) -> Result<(Entry, &str), BrainError> {
    let (title, rest) = take_enclosed(input, '[', ']')?;
    let (tags, rest) = take_enclosed(rest, '(', ')')?;
    let (links, rest) = take_enclosed(rest, '(', ')')?;
    let (text, rest) = take_enclosed(rest, '"', '"')?;

    Ok((
        Entry {
            title: title.trim().to_string(),
            tags: split_list(tags),
            links: split_list(links),
            text: text.to_string(),
        },
        rest,
    ))
}

fn take_enclosed(input: &str, open: char, close: char) -> Result<(&str, &str), BrainError> {
    let body = input
        .trim_start()
        .strip_prefix(open)
        .ok_or(BrainError::MissingOpenBrace)?;
    let end = body.find(close).ok_or(BrainError::MissingClosingBrace)?;

    Ok((&body[..end], &body[end + close.len_utf8()..]))
}

fn split_list(s: &str) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

fn push_word(s: &mut String, word: &str) {
    if !s.is_empty() {
        s.push(' ');
    }
    s.push_str(word);
}

fn add(config: Config, args: &mut env::Args) -> Result<(), Box<dyn Error>> {
    let mut entry = Entry {
        title: String::new(),
        tags: Vec::new(),
        links: Vec::new(),
        text: String::new(),
    };
    let mut active = Active::Entry;

    for arg in args {
        match arg.as_str() {
            "--tags" => {
                active = Active::Tags;
                continue;
            }
            "--links" => {
                active = Active::Links;
                continue;
            }
            "--text" => {
                active = Active::Text;
                continue;
            }
            _ => {}
        }

        match active {
            Active::Entry => push_word(&mut entry.title, &arg),
            Active::Tags => entry.tags.push(arg),
            Active::Links => entry.links.push(arg),
            Active::Text => push_word(&mut entry.text, &arg),
        }
    }

    if entry.title.is_empty() {
        return Err(BrainError::MissingTitle.into());
    }

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&config.config_file)?;
    writeln!(file)?;
    write!(file, "{entry}")?;

    Ok(())
}

fn run() -> Result<(), Box<dyn Error>> {
    let config = Config::new()?;
    let entries = parse_entries(config.entries_str.as_str())?;

    dbg!(entries);

    let mut args = env::args();

    let _program = args.next().unwrap();
    let operation = args.next().ok_or(BrainError::MissingOperation)?;

    match operation.as_str() {
        "add" => add(config, &mut args)?,
        "get" => println!("Getting smth"),
        _ => return Err(BrainError::UnknownOperation.into()),
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Error: {e}");
            ExitCode::FAILURE
        }
    }
}

// Tests
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enclosed() {
        let (result, _) = take_enclosed("[Entry]", '[', ']').unwrap();
        assert_eq!(result, "Entry");
    }

    #[test]
    fn enclosed1() {
        let (result, _) = take_enclosed("\"Paragraph\"", '"', '"').unwrap();
        assert_eq!(result, "Paragraph");
    }
}
