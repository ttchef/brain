use colored::Colorize;
use core::fmt;
use std::collections::BTreeMap;
use std::error::Error;
use std::fs::{OpenOptions, create_dir_all, read_to_string, write};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::{env, io};

use crate::BrainError::MissingTitle;

#[derive(Debug)]
enum BrainError {
    FailedToFindConfigDir,
    UnknownOperation,
    MissingOpenBrace,
    MissingClosingBrace,
    MissingTitle,
    EntryNotFound,
    InvalidEntry,
    MissingShowParameter,
    UnknownShowParameter,
    AtLine(usize, Box<BrainError>),
}

impl fmt::Display for BrainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BrainError::FailedToFindConfigDir => write!(f, "failed to find config dir"),
            BrainError::UnknownOperation => write!(f, "unknown operation"),
            BrainError::MissingOpenBrace => write!(f, "missing open brace"),
            BrainError::MissingClosingBrace => write!(f, "missing closing brace"),
            BrainError::MissingTitle => write!(f, "missing title"),
            BrainError::EntryNotFound => write!(f, "entry not found"),
            BrainError::InvalidEntry => write!(f, "invalid entry"),
            BrainError::MissingShowParameter => write!(f, "missing show parameter"),
            BrainError::UnknownShowParameter => write!(f, "unknown show parameter"),
            BrainError::AtLine(line, cause) => write!(f, "config file line {line}: {cause}"),
        }
    }
}

impl Error for BrainError {}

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

impl Entry {
    fn valid(&self) -> Result<(), BrainError> {
        let bad = self.title.contains(']')
            || self.text.contains('"')
            || self.tags.iter().chain(&self.links).any(|s| s.contains(')'));
        if bad {
            Err(BrainError::InvalidEntry)
        } else {
            Ok(())
        }
    }

    fn print_pretty(&self) {
        println!("[{}]", self.title.bold().cyan());

        if !self.tags.is_empty() {
            let tags = self
                .tags
                .iter()
                .map(|t| format!("#{t}"))
                .collect::<Vec<_>>()
                .join(" ");
            println!("  {}", tags.yellow());
        }

        for link in &self.links {
            println!("  {} {}", "->".dimmed(), link.blue().underline());
        }

        for line in self.text.lines() {
            println!("  {}", line);
        }
    }
}

impl fmt::Display for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "[{}]", self.title)?;
        writeln!(f, "({})", self.tags.join(", "))?;
        writeln!(f, "({})", self.links.join(", "))?;
        writeln!(f, "\"{}\"", self.text)
    }
}

struct Config {
    config_file: PathBuf,
    entries: Vec<Entry>,
}

impl Config {
    fn new() -> Result<Self, Box<dyn Error>> {
        let entry_file = config_path()?;

        create_dir_all(&entry_file.parent().unwrap())?;

        let data = match read_to_string(&entry_file) {
            Ok(d) => d,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e.into()),
        };

        Ok(Config {
            entries: parse_entries(&data)?,
            config_file: entry_file,
        })
    }

    fn write_entries(&self, entries: &[&Entry]) -> std::io::Result<()> {
        let out = entries
            .iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        write(&self.config_file, out)
    }
}

fn config_path() -> Result<PathBuf, Box<dyn Error>> {
    let config_dir = dirs::config_dir()
        .ok_or(BrainError::FailedToFindConfigDir)?
        .join("brain")
        .join("entries.txt");
    Ok(config_dir)
}

fn parse_entries(input: &str) -> Result<Vec<Entry>, BrainError> {
    let mut entries = Vec::new();
    let mut remaining = input;

    while !remaining.trim().is_empty() {
        match parse_entry(remaining) {
            Ok((entry, rest)) => {
                entries.push(entry);
                remaining = rest;
            }
            Err(e) => {
                let offset = input.len() - remaining.trim_start().len();
                let line = input[..offset].matches('\n').count() + 1;
                return Err(BrainError::AtLine(line, Box::new(e)));
            }
        }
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

struct Query {
    title: String,
    tags: Vec<String>,
}

impl Query {
    fn parse(args: &mut env::Args) -> Self {
        let mut query = Query {
            title: String::new(),
            tags: Vec::new(),
        };
        let mut in_tags = false;

        for arg in args {
            if arg == "--tags" {
                in_tags = true;
                continue;
            }

            if in_tags {
                query.tags.extend(split_list(&arg));
            } else {
                push_word(&mut query.title, &arg);
            }
        }

        query
    }

    fn matches(&self, entry: &Entry) -> bool {
        let title_ok = self.title.is_empty() || entry.title.contains(&self.title);

        let tags_ok = self
            .tags
            .iter()
            .all(|wanted| entry.tags.iter().any(|t| t.eq(wanted)));

        title_ok && tags_ok
    }
}

fn push_word(s: &mut String, word: &str) {
    if !s.is_empty() {
        s.push(' ');
    }
    s.push_str(word);
}

fn add(config: &Config, args: &mut env::Args) -> Result<(), Box<dyn Error>> {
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
            Active::Tags => entry.tags.extend(split_list(&arg)),
            Active::Links => entry.links.extend(split_list(&arg)),
            Active::Text => push_word(&mut entry.text, &arg),
        }
    }

    if entry.title.is_empty() {
        return Err(BrainError::MissingTitle.into());
    }

    entry.valid()?;

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&config.config_file)?;
    writeln!(file)?;
    write!(file, "{entry}")?;

    println!("{} entry '{}'", "Added".green().bold(), entry.title.cyan());

    Ok(())
}

fn rm(config: &Config, args: &mut env::Args) -> Result<(), Box<dyn Error>> {
    let title = args.collect::<Vec<_>>().join(" ");

    if title.is_empty() {
        return Err(MissingTitle.into());
    }

    if let Ok(i) = title.parse::<usize>() {
        if i >= config.entries.len() {
            return Err(BrainError::EntryNotFound.into());
        }
        let kept: Vec<&Entry> = config
            .entries
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, e)| e)
            .collect();
        config.write_entries(&kept)?;
        println!("{} entry {i}", "Removed".green().bold());
        return Ok(());
    }

    let kept: Vec<&Entry> = config
        .entries
        .iter()
        .filter(|e| !e.title.eq(&title))
        .collect();

    let removed = config.entries.len() - kept.len();
    if removed == 0 {
        return Err(BrainError::EntryNotFound.into());
    }

    config.write_entries(&kept)?;
    println!(
        "{} {removed} entr{}",
        "Removed".green().bold(),
        if removed == 1 { "y" } else { "ies" }
    );

    Ok(())
}

fn get(config: &Config, args: &mut env::Args) -> Result<(), Box<dyn Error>> {
    let query = Query::parse(args);

    let found: Vec<&Entry> = config.entries.iter().filter(|e| query.matches(e)).collect();

    if found.is_empty() {
        return Err(BrainError::EntryNotFound.into());
    }

    for (i, entry) in found.iter().enumerate() {
        if i > 0 {
            println!();
        }
        entry.print_pretty();
    }

    Ok(())
}

fn show(config: &Config, args: &mut env::Args) -> Result<(), BrainError> {
    let what = args.next().ok_or(BrainError::MissingShowParameter)?;

    match what.as_str() {
        "titles" => {
            for (i, e) in config.entries.iter().enumerate() {
                println!("{} {}", format!("{i}:").dimmed(), e.title.cyan());
            }
        }
        "tags" => {
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for tag in config.entries.iter().flat_map(|e| &e.tags) {
                *counts.entry(tag.as_str()).or_insert(0) += 1;
            }
            for (tag, n) in counts {
                println!(
                    "{} {}",
                    format!("#{tag}").yellow(),
                    format!("({n})").dimmed()
                );
            }
        }
        _ => return Err(BrainError::UnknownShowParameter),
    }

    Ok(())
}

fn help() {
    let usage = "Usage".yellow().bold();

    // Overall
    println!(
        "{} is a note taking program where you can save entries in an",
        "brain".green().bold()
    );
    println!("ordered fashion with a tags system to easly search for specific entries\n");
    println!("Commands: ");
    // add
    println!(
        "\t'{}'\t{usage}: brain add <title> --tags <tags> --links <links> --text <text>",
        "add".red().bold()
    );
    println!("\t\tAdds a new entry to the list");
    println!("\t\tNotice that you can leave out anything you dont need except the title");
    // rm
    println!("\t'{}'\t{usage}: brain rm <title/index>", "rm".red().bold());
    println!("\t\tWill remove the fitting entries from the list");
    println!(
        "\t\tYou can also remove by index which you get from the '{}' command when listing titles",
        "show".red().bold()
    );
    // get
    println!(
        "\t'{}'\t{usage}: brain get <title> --tags <tags>",
        "get".red().bold()
    );
    println!("\t\tPrints out all the entries fitting the condition");
    println!("\t\tNotice you can leave out title or tags if you dont need them");
    // show
    println!(
        "\t'{}'\t{usage}: brain show <either 'titles or 'tags'>",
        "show".red().bold()
    );
    println!("\t\tWith the option of titles it will print out every title in the list");
    println!(
        "\t\tWith the option of tags it will print out every tag in the list and how often it occurs"
    );
    // help
    println!("\t'{}'\t{usage}: brain help", "help".red().bold());
    println!("\t\tPrint out this help window");
    // file
    println!("\t'{}'\t{usage}: brain file", "file".red().bold());
    println!("\t\tPrints out the path to the config file");
    // open
    println!("\t'{}'\t{usage}: brain open <index>", "open".red().bold());
    println!("\t\tOpens all the links of an entry in your web browser");
}

fn open_links(config: &Config, args: &mut env::Args) -> Result<(), Box<dyn Error>> {
    let i: usize = args
        .next()
        .ok_or(BrainError::MissingTitle)?
        .parse()
        .map_err(|_| "expected an entry index, see 'brain show titles'")?;

    let entry = config.entries.get(i).ok_or(BrainError::EntryNotFound)?;
    if entry.links.is_empty() {
        return Err("that entry has no links".into());
    }

    for link in &entry.links {
        open::that(link)?;
        println!("{} {}", "Opened".green().bold(), link.blue().underline());
    }
    Ok(())
}

fn run() -> Result<(), Box<dyn Error>> {
    let mut args = env::args();
    let _program = args.next().unwrap();

    let Some(operation) = args.next() else {
        help();
        return Ok(());
    };

    // Operations before loading
    match operation.as_str() {
        "help" => {
            help();
            return Ok(());
        }
        "file" => {
            println!(
                "Config path: {}",
                config_path()?.to_string_lossy().magenta().bold()
            );
            return Ok(());
        }
        _ => {}
    }

    let config = Config::new()?;

    match operation.as_str() {
        "add" => add(&config, &mut args)?,
        "rm" => rm(&config, &mut args)?,
        "get" => get(&config, &mut args)?,
        "show" => show(&config, &mut args)?,
        "open" => open_links(&config, &mut args)?,
        _ => return Err(BrainError::UnknownOperation.into()),
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{} {e}", "Error:".red().bold());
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
