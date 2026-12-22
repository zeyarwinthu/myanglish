mod kwic;

use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use engine::{Engine, EngineConfig, State, binary};

use kwic::Corpus;

const PAGE: usize = 9;
const KWIC_LINES: usize = 5;
const BENCH_LETTERS: usize = 20;
const SPLITS: [&str; 3] = ["tune", "dev", "holdout"];
const GATE_MIN_PAIRS: usize = 1000;
const GATE_TOP5_PERCENT: f64 = 90.0;
const BENCH_ROUNDS: usize = 10;

const HELP: &str = "\
Type Myanglish and press Enter to add it to the input. Then:
  1-9          commit that candidate
  (empty line) commit the highlighted candidate (like Space)
  + / -        move the highlight down / up
  <            backspace (one per <)
  !            keep the Latin text as typed (like Enter)
  . or ,       commit, then add ။ or ၊ after Myanmar text (. or , after Latin or digits)
  :set punct on|off           Myanmar punctuation for . and , (default on)
  :set digits latin|myanmar   digits stay Latin with Myanmar offered second, or always Myanmar
  :reset       clear the input
  :forget W    forget the learned word W
  :kwic W      show the 5 most frequent corpus contexts of the Myanmar word W
  :help        show this help
  :q           quit";

const USAGE: &str = "\
usage:
  engine-cli [--dict PATH] [--spec DIR] [--user PATH] [--corpus FILE ...]
  engine-cli eval [--dict PATH] [--spec DIR] [--split tune|dev|holdout|all]
                  [--gate|--chunks|--phrase] [FILE]
  engine-cli build-dict [--dict PATH] [--spec DIR] [--out DIR]
  engine-cli bench [--dict PATH] [--spec DIR] [--rounds N] [FILE]

Without --dict, data/dict.tsv is used if it exists, else the sample dictionary.
--dict may also name a folder made by build-dict (binary mode; --spec is then not used).
eval reads myanglish<TAB>myanmar[<TAB>topic<TAB>split] lines from FILE (default
data/testset.tsv, made by tools/import_testset.py). --split picks the tune, dev or holdout
rows. Misses are never printed for holdout rows. CER is the character error rate of
candidate 1 (edit distance over characters, spaces ignored).
--chunks types each space-separated chunk alone and commits its candidate 1, as a user
pressing Space after each word does (a part word is followed by candidate 1 of the rest).
Each phrase starts a new engine, so picks never carry over (use a build-dict folder).
--phrase types the spaces too, as syllable breaks, and converts the whole phrase at once.
--gate checks the Phase 1 gate: top-5 >= 90% on the holdout rows of a test set with at
least 1,000 pairs (it prints \"waiting on data\" until then).
The REPL learns picks in --user (default target/user.tsv); eval and bench start with no
picks unless --user is given.
build-dict turns the TSV dictionary, the pairs.tsv and syllables.tsv beside it and the
spec into a new folder (default dict-<version> beside the dictionary).
bench types 20-letter inputs taken from the Myanglish column of FILE (default
data/testset.tsv, else the sample test set) and reports load time and time per key.
:kwic reads the --corpus files (default data/raw/myword/bigram-phrase.txt*).";

enum Command {
    Repl,
    Eval(PathBuf, EvalOptions),
    BuildDict(Option<PathBuf>),
    Bench(PathBuf, usize),
}

#[derive(Clone, Copy)]
struct EvalOptions {
    split: Option<&'static str>,
    gate: bool,
    chunks: bool,
    phrase: bool,
}

struct Args {
    command: Command,
    config: EngineConfig,
    temporary_user: Option<PathBuf>,
    corpus: Vec<PathBuf>,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args = parse_args(std::env::args().skip(1))?;
    let temporary_user = args.temporary_user.clone();
    let result = run_command(args);
    if let Some(path) = temporary_user {
        let _ = std::fs::remove_file(path);
    }
    result
}

fn run_command(args: Args) -> Result<(), String> {
    match &args.command {
        Command::BuildDict(out) => return build_dict(&args.config, out.as_deref()),
        Command::Bench(file, rounds) => return bench(args.config.clone(), file, *rounds),
        Command::Eval(file, options) if options.gate && !file.exists() => {
            println!(
                "Phase 1 gate: waiting on data ({} not found; import it with tools/import_testset.py)",
                file.display()
            );
            return Ok(());
        }
        Command::Repl | Command::Eval(..) => {}
    }
    let dict_path = args.config.dict_path.clone();
    let config = args.config.clone();
    let mut engine = Engine::new(args.config).map_err(|e| e.to_string())?;
    println!(
        "Dictionary: {} ({} words, {} word pairs)",
        dict_path.display(),
        engine.dictionary_len(),
        engine.pairs_len()
    );
    match args.command {
        Command::Repl => repl(&mut engine, &args.corpus).map_err(|e| e.to_string()),
        Command::Eval(file, options) => eval(&mut engine, &config, &file, options),
        Command::BuildDict(_) | Command::Bench(..) => Ok(()),
    }
}

fn build_dict(config: &EngineConfig, out: Option<&Path>) -> Result<(), String> {
    let built = binary::build(&config.dict_path, &config.spec_dir).map_err(|e| e.to_string())?;
    let dir = match out {
        Some(dir) => dir.to_path_buf(),
        None => config
            .dict_path
            .parent()
            .unwrap_or(Path::new("."))
            .join(format!("dict-{}", built.version)),
    };
    if out.is_none() && dir.is_dir() {
        println!(
            "{} already exists: nothing changed since that build",
            dir.display()
        );
        return Ok(());
    }
    built.write(&dir).map_err(|e| e.to_string())?;
    println!(
        "Built {} ({} words, {} keys, {} word pairs)",
        dir.display(),
        built.words,
        built.keys,
        built.pairs
    );
    let mut total = 0;
    for (name, size) in built.sizes() {
        println!("  {name:<10} {size:>11} bytes");
        total += size;
    }
    println!("  {:<10} {total:>11} bytes", "total");
    Ok(())
}

fn workspace_root() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest.parent().unwrap_or(manifest).to_path_buf()
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let root = workspace_root();
    let mut sub: Option<String> = None;
    let mut out = None;
    let mut rounds = None;
    let mut split: Option<&'static str> = None;
    let mut gate = false;
    let mut chunks = false;
    let mut phrase = false;
    let mut dict = None;
    let mut spec = None;
    let mut user = None;
    let mut file = None;
    let mut corpus = Vec::new();
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or(format!("{name} needs a value"));
        match arg.as_str() {
            "--dict" => dict = Some(PathBuf::from(value("--dict")?)),
            "--spec" => spec = Some(PathBuf::from(value("--spec")?)),
            "--user" => user = Some(PathBuf::from(value("--user")?)),
            "--corpus" => corpus.push(PathBuf::from(value("--corpus")?)),
            "--out" => out = Some(PathBuf::from(value("--out")?)),
            "--split" => {
                let name = value("--split")?;
                split = match name.as_str() {
                    "all" => None,
                    "tune" => Some("tune"),
                    "dev" => Some("dev"),
                    "holdout" => Some("holdout"),
                    _ => {
                        return Err(format!(
                            "--split {name:?} must be tune, dev, holdout or all"
                        ));
                    }
                };
            }
            "--gate" => gate = true,
            "--chunks" => chunks = true,
            "--phrase" => phrase = true,
            "--rounds" => {
                let n = value("--rounds")?;
                rounds = Some(
                    n.parse::<usize>()
                        .ok()
                        .filter(|&n| n > 0)
                        .ok_or(format!("--rounds {n:?} is not a positive number"))?,
                );
            }
            "-h" | "--help" => return Err(USAGE.to_string()),
            "eval" | "build-dict" | "bench" if sub.is_none() => sub = Some(arg.clone()),
            other
                if matches!(sub.as_deref(), Some("eval" | "bench"))
                    && file.is_none()
                    && !other.starts_with('-') =>
            {
                file = Some(PathBuf::from(other));
            }
            other => return Err(format!("unexpected argument {other:?}\n{USAGE}")),
        }
    }
    let dict_path = dict.unwrap_or_else(|| {
        let built = root.join("data").join("dict.tsv");
        if built.exists() {
            built
        } else {
            ["engine", "tests", "data", "sample_dict.tsv"]
                .iter()
                .fold(root.clone(), |path, part| path.join(part))
        }
    });
    let temporary_user = (user.is_none() && matches!(sub.as_deref(), Some("eval" | "bench")))
        .then(|| std::env::temp_dir().join(format!("myanglish-eval-{}.tsv", std::process::id())));
    let config = EngineConfig {
        dict_path,
        spec_dir: spec.unwrap_or_else(|| root.join("spec")),
        user_path: user
            .or_else(|| temporary_user.clone())
            .unwrap_or_else(|| root.join("target").join("user.tsv")),
    };
    let command = match sub.as_deref() {
        Some("eval") => {
            let split = if gate { Some("holdout") } else { split.take() };
            Command::Eval(
                file.unwrap_or_else(|| root.join("data").join("testset.tsv")),
                EvalOptions {
                    split,
                    gate,
                    chunks: std::mem::take(&mut chunks),
                    phrase: std::mem::take(&mut phrase),
                },
            )
        }
        Some("build-dict") => Command::BuildDict(out.take()),
        Some("bench") => Command::Bench(
            file.unwrap_or_else(|| {
                let real = root.join("data").join("testset.tsv");
                if real.exists() {
                    real
                } else {
                    root.join("engine")
                        .join("tests")
                        .join("data")
                        .join("sample_testset.tsv")
                }
            }),
            rounds.take().unwrap_or(BENCH_ROUNDS),
        ),
        _ => Command::Repl,
    };
    if out.is_some() {
        return Err(format!("--out is only for build-dict\n{USAGE}"));
    }
    if rounds.is_some() {
        return Err(format!("--rounds is only for bench\n{USAGE}"));
    }
    if split.is_some() || (gate && !matches!(command, Command::Eval(..))) {
        return Err(format!(
            "--split and --gate are only for eval, and not together\n{USAGE}"
        ));
    }
    if chunks
        || phrase
        || matches!(command, Command::Eval(_, o) if [o.gate, o.chunks, o.phrase].iter().filter(|&&on| on).count() > 1)
    {
        return Err(format!(
            "--chunks and --phrase are only for eval, and not with --gate or each other\n{USAGE}"
        ));
    }
    if corpus.is_empty() {
        corpus = kwic::default_files(&root.join("data").join("raw").join("myword"));
    }
    Ok(Args {
        command,
        config,
        temporary_user,
        corpus,
    })
}

fn repl(engine: &mut Engine, corpus_files: &[PathBuf]) -> io::Result<()> {
    println!("{HELP}");
    let mut shown_error = String::new();
    warn_user_error(engine, &mut shown_error);
    let mut corpus: Option<Corpus> = None;
    let stdin = io::stdin();
    let mut output = String::new();
    let mut line = String::new();
    loop {
        print!("> ");
        io::stdout().flush()?;
        line.clear();
        if stdin.lock().read_line(&mut line)? == 0 {
            break;
        }
        let input = line.trim_end_matches(['\r', '\n']);
        let state = engine.state();
        let committed = match input {
            ":q" | ":quit" => break,
            ":help" => {
                println!("{HELP}");
                None
            }
            ":reset" => {
                engine.reset();
                None
            }
            "" if state.candidates.is_empty() => None,
            "" => Some(engine.commit(state.selected).text),
            "!" => Some(engine.commit_raw()),
            "+" => {
                engine.move_selection(1);
                None
            }
            "-" => {
                engine.move_selection(-1);
                None
            }
            _ if input.chars().all(|c| c == '<') => {
                for _ in input.chars() {
                    engine.backspace();
                }
                None
            }
            _ if input.len() == 1 && matches!(input.as_bytes().first(), Some(b'1'..=b'9')) => {
                let index = input.parse::<usize>().unwrap_or(1).saturating_sub(1);
                if index < state.candidates.len() {
                    Some(engine.commit(index).text)
                } else {
                    println!("no candidate {input}");
                    None
                }
            }
            _ => {
                if let Some(word) = input.strip_prefix(":forget ") {
                    engine.forget(word.trim());
                    println!("forgot {}", word.trim());
                    None
                } else if let Some(setting) = input.strip_prefix(":set ") {
                    apply_setting(engine, setting.trim());
                    None
                } else if let Some(word) = input.strip_prefix(":kwic") {
                    show_kwic(&mut corpus, corpus_files, word.trim());
                    None
                } else {
                    let text: String = input
                        .chars()
                        .filter_map(|ch| engine.key(ch).commit)
                        .collect();
                    (!text.is_empty()).then_some(text)
                }
            }
        };
        if let Some(text) = committed {
            println!("committed: {text}");
            output.push_str(&text);
            println!("output:    {output}");
        }
        show(&engine.state());
        warn_user_error(engine, &mut shown_error);
    }
    Ok(())
}

fn warn_user_error(engine: &Engine, shown: &mut String) {
    if let Some(error) = engine.user_error().map(ToString::to_string)
        && error != *shown
    {
        println!("warning: learned picks: {error}");
        *shown = error;
    }
}

fn apply_setting(engine: &mut Engine, setting: &str) {
    let mut settings = engine.settings();
    match setting {
        "punct on" => settings.myanmar_punctuation = true,
        "punct off" => settings.myanmar_punctuation = false,
        "digits latin" => settings.always_myanmar_digits = false,
        "digits myanmar" => settings.always_myanmar_digits = true,
        _ => {
            println!(
                "unknown setting {setting:?}: try :set punct on|off or :set digits latin|myanmar"
            );
            return;
        }
    }
    engine.set_settings(settings);
    println!(
        "punct {}, digits {}",
        if settings.myanmar_punctuation {
            "on"
        } else {
            "off"
        },
        if settings.always_myanmar_digits {
            "myanmar"
        } else {
            "latin"
        }
    );
}

fn show_kwic(corpus: &mut Option<Corpus>, files: &[PathBuf], word: &str) {
    if word.is_empty() {
        println!("usage: :kwic WORD");
        return;
    }
    if corpus.is_none() {
        println!("loading {} corpus file(s)...", files.len());
        match Corpus::load(files) {
            Ok(loaded) => *corpus = Some(loaded),
            Err(message) => {
                println!("{message}");
                return;
            }
        }
    }
    let Some(corpus) = corpus.as_ref() else {
        return;
    };
    let lines = corpus.search(word, KWIC_LINES);
    if lines.is_empty() {
        println!("no lines contain the word {word}");
    }
    for line in lines {
        println!("{line}");
    }
}

fn show(state: &State) {
    if state.preedit.is_empty() {
        return;
    }
    println!("  input: {}", state.preedit);
    for (index, candidate) in state.candidates.iter().take(PAGE).enumerate() {
        let mark = if index == state.selected { "<" } else { "" };
        println!("  {}. {candidate} {mark}", index + 1);
    }
    if state.candidates.len() > PAGE {
        println!("  (+{} more)", state.candidates.len() - PAGE);
    }
}

fn eval(
    engine: &mut Engine,
    config: &EngineConfig,
    path: &Path,
    options: EvalOptions,
) -> Result<(), String> {
    let rows = read_testset(path)?;
    let mut selected: Vec<&TestRow> = Vec::new();
    for row in &rows {
        let wanted = match (options.split, row.split.as_deref()) {
            (None, _) => true,
            (Some(split), Some(row_split)) => split == row_split,
            (Some(_), None) => {
                return Err(format!(
                    "{}:{}: no split column; import the test set with tools/import_testset.py",
                    path.display(),
                    row.line
                ));
            }
        };
        if wanted {
            selected.push(row);
        }
    }
    if options.phrase {
        println!("Test set: {} (spaces are typed)", path.display());
    } else {
        println!("Test set: {} (spaces are ignored)", path.display());
    }
    if let Some(split) = options.split {
        println!("Split: {split} ({} of {} rows)", selected.len(), rows.len());
    }
    if options.chunks {
        println!("Mode: chunks (candidate 1 of each space-separated chunk, as with Space)");
    }
    if options.phrase {
        println!("Mode: phrase (spaces are syllable breaks; the whole phrase converts at once)");
    }
    let scratch =
        std::env::temp_dir().join(format!("myanglish-eval-chunks-{}.tsv", std::process::id()));
    let mut total = Score::default();
    let mut topics: BTreeMap<&str, Score> = BTreeMap::new();
    let mut timings: Vec<Duration> = Vec::new();
    let mut hidden = 0;
    for row in &selected {
        let expected = strip_spaces(&row.expected);
        let outcome = if options.chunks {
            let typed = type_chunks(config, &scratch, &row.latin, &expected, &mut timings);
            let _ = std::fs::remove_file(&scratch);
            typed?
        } else {
            type_whole(engine, &row.latin, &expected, options.phrase, &mut timings)
        };
        let expected_chars: Vec<char> = expected.chars().collect();
        let got_chars: Vec<char> = strip_spaces(&outcome.first).chars().collect();
        let edits = edit_distance(&got_chars, &expected_chars);
        total.add(outcome.rank, edits, expected_chars.len());
        if let Some(topic) = row.topic.as_deref() {
            topics
                .entry(topic)
                .or_default()
                .add(outcome.rank, edits, expected_chars.len());
        }
        if outcome.rank == Some(0) {
            continue;
        }
        if row.split.as_deref() == Some("holdout") {
            hidden += 1;
            continue;
        }
        if options.chunks {
            println!(
                "  miss: {} -> {expected}; got {} ({edits} edits)",
                row.latin, outcome.first
            );
            for line in &outcome.details {
                println!("    {line}");
            }
        } else {
            let place = outcome
                .rank
                .map_or("not found".to_string(), |r| format!("rank {}", r + 1));
            println!(
                "  miss ({place}): {} -> {expected}; got {}",
                row.latin,
                outcome.details.join(" | ")
            );
        }
    }
    engine.reset();
    if total.count == 0 {
        return Err(format!("{}: no test lines", path.display()));
    }
    if hidden > 0 {
        println!("  ({hidden} misses in holdout rows are not shown)");
    }
    println!("{} phrases", total.count);
    if options.chunks {
        println!(
            "right (candidate 1 per chunk): {}/{} ({:.1}%)",
            total.top1,
            total.count,
            percent(total.top1, total.count)
        );
    } else {
        println!(
            "top-1: {}/{} ({:.1}%)",
            total.top1,
            total.count,
            percent(total.top1, total.count)
        );
        println!(
            "top-5: {}/{} ({:.1}%)",
            total.top5,
            total.count,
            percent(total.top5, total.count)
        );
    }
    println!(
        "CER: {:.1}% ({} edits in {} characters)",
        percent(total.edits, total.chars),
        total.edits,
        total.chars
    );
    if topics.len() > 1 {
        for (topic, score) in &topics {
            if options.chunks {
                println!(
                    "  {topic}: {} phrases, right {:.1}%, CER {:.1}%",
                    score.count,
                    percent(score.top1, score.count),
                    percent(score.edits, score.chars)
                );
            } else {
                println!(
                    "  {topic}: {} phrases, top-1 {:.1}%, top-5 {:.1}%, CER {:.1}%",
                    score.count,
                    percent(score.top1, score.count),
                    percent(score.top5, score.count),
                    percent(score.edits, score.chars)
                );
            }
        }
    }
    timings.sort_unstable();
    if let (Some(p99), Some(max)) = (timings.get(timings.len() * 99 / 100), timings.last()) {
        println!(
            "time per keystroke: p99 {:.2} ms, max {:.2} ms ({} keystrokes; use --release for real numbers)",
            p99.as_secs_f64() * 1000.0,
            max.as_secs_f64() * 1000.0,
            timings.len()
        );
    }
    if options.gate {
        let top5 = percent(total.top5, total.count);
        let summary = format!(
            "holdout top-5 {top5:.1}%, {} pairs in the test set",
            rows.len()
        );
        if rows.len() < GATE_MIN_PAIRS {
            println!("Phase 1 gate: waiting on data ({summary}; it needs {GATE_MIN_PAIRS})");
        } else if top5 >= GATE_TOP5_PERCENT {
            println!("Phase 1 gate: PASS ({summary})");
        } else {
            println!("Phase 1 gate: FAIL ({summary}; it needs {GATE_TOP5_PERCENT}%)");
            return Err("the Phase 1 gate failed".to_string());
        }
    }
    Ok(())
}

struct Outcome {
    first: String,
    rank: Option<usize>,
    details: Vec<String>,
}

fn type_whole(
    engine: &mut Engine,
    latin: &str,
    expected: &str,
    spaces: bool,
    timings: &mut Vec<Duration>,
) -> Outcome {
    engine.reset();
    let mut state = engine.state();
    let mut committed = String::new();
    let typed = if spaces {
        latin.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        strip_spaces(latin)
    };
    for ch in typed.chars() {
        let start = Instant::now();
        let result = engine.key(ch);
        timings.push(start.elapsed());
        if let Some(text) = result.commit {
            committed.push_str(&text);
        }
        state = result.state;
    }
    let options: Vec<String> = if state.candidates.is_empty() {
        vec![committed.clone()]
    } else {
        state
            .candidates
            .iter()
            .map(|c| format!("{committed}{c}"))
            .collect()
    };
    let rank = options.iter().position(|c| strip_spaces(c) == expected);
    Outcome {
        first: options.first().cloned().unwrap_or_default(),
        rank,
        details: options.into_iter().take(5).collect(),
    }
}

fn type_chunks(
    config: &EngineConfig,
    scratch: &Path,
    latin: &str,
    expected: &str,
    timings: &mut Vec<Duration>,
) -> Result<Outcome, String> {
    let _ = std::fs::remove_file(scratch);
    if config.user_path.is_file() {
        std::fs::copy(&config.user_path, scratch)
            .map_err(|e| format!("{}: {e}", config.user_path.display()))?;
    }
    let mut engine = Engine::new(EngineConfig {
        user_path: scratch.to_path_buf(),
        ..config.clone()
    })
    .map_err(|e| e.to_string())?;
    let mut text = String::new();
    let mut details = Vec::new();
    for chunk in latin.split_whitespace() {
        let mut got = String::new();
        let mut state = engine.state();
        for ch in chunk.chars() {
            let start = Instant::now();
            let result = engine.key(ch);
            timings.push(start.elapsed());
            if let Some(committed) = result.commit {
                got.push_str(&committed);
            }
            state = result.state;
        }
        let list: Vec<String> = state
            .candidates
            .iter()
            .zip(&state.consumed)
            .take(5)
            .map(|(candidate, &used)| {
                let rest: String = state.preedit.chars().skip(used).collect();
                if rest.is_empty() {
                    candidate.clone()
                } else {
                    format!("{candidate}+{rest}")
                }
            })
            .collect();
        got.push_str(&commit_first(&mut engine));
        details.push(format!("{chunk} -> {got} [{}]", list.join(" | ")));
        text.push_str(&got);
    }
    let rank = (strip_spaces(&text) == expected).then_some(0);
    Ok(Outcome {
        first: text,
        rank,
        details,
    })
}

fn commit_first(engine: &mut Engine) -> String {
    let mut out = String::new();
    loop {
        let before = engine.state().preedit.chars().count();
        if before == 0 {
            return out;
        }
        let commit = engine.commit(0);
        out.push_str(&commit.text);
        if commit.state.preedit.chars().count() >= before {
            out.push_str(&engine.commit_raw());
            return out;
        }
    }
}

fn edit_distance(a: &[char], b: &[char]) -> usize {
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, &x) in a.iter().enumerate() {
        let mut current = Vec::with_capacity(b.len() + 1);
        current.push(i + 1);
        for (j, &y) in b.iter().enumerate() {
            let substitute = previous[j] + usize::from(x != y);
            let delete = previous[j + 1] + 1;
            let insert = current[j] + 1;
            current.push(substitute.min(delete).min(insert));
        }
        previous = current;
    }
    previous[b.len()]
}

#[derive(Default)]
struct Score {
    count: usize,
    top1: usize,
    top5: usize,
    edits: usize,
    chars: usize,
}

impl Score {
    fn add(&mut self, rank: Option<usize>, edits: usize, chars: usize) {
        self.count += 1;
        if rank == Some(0) {
            self.top1 += 1;
        }
        if rank.is_some_and(|r| r < 5) {
            self.top5 += 1;
        }
        self.edits += edits;
        self.chars += chars;
    }
}

struct TestRow {
    line: usize,
    latin: String,
    expected: String,
    topic: Option<String>,
    split: Option<String>,
}

fn read_testset(path: &Path) -> Result<Vec<TestRow>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut rows = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split('\t');
        let (Some(latin), Some(expected)) = (fields.next(), fields.next()) else {
            return Err(format!(
                "{}:{}: expected myanglish<TAB>myanmar[<TAB>topic<TAB>split]",
                path.display(),
                index + 1
            ));
        };
        let topic = fields.next().filter(|t| !t.is_empty()).map(String::from);
        let split = fields.next().filter(|s| !s.is_empty()).map(String::from);
        if let Some(split) = split.as_deref()
            && !SPLITS.contains(&split)
        {
            return Err(format!(
                "{}:{}: split {split:?} is not tune, dev or holdout",
                path.display(),
                index + 1
            ));
        }
        rows.push(TestRow {
            line: index + 1,
            latin: latin.to_string(),
            expected: expected.to_string(),
            topic,
            split,
        });
    }
    Ok(rows)
}

fn bench(config: EngineConfig, path: &Path, rounds: usize) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let phrases: Vec<String> = text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split('\t').next())
        .map(|p| {
            p.chars()
                .filter(char::is_ascii_alphabetic)
                .collect::<String>()
        })
        .filter(|p| !p.is_empty())
        .collect();
    let letters: Vec<char> = phrases.concat().chars().collect();
    if letters.is_empty() {
        return Err(format!("{}: no test lines", path.display()));
    }
    let starts: Vec<usize> = phrases
        .iter()
        .scan(0, |at, p| {
            let start = *at;
            *at += p.len();
            Some(start)
        })
        .collect();

    let dict_path = config.dict_path.clone();
    let start = Instant::now();
    let mut engine = Engine::new(config).map_err(|e| e.to_string())?;
    let load = start.elapsed();
    println!(
        "Dictionary: {} ({} words, {} word pairs), loaded in {:.1} ms",
        dict_path.display(),
        engine.dictionary_len(),
        engine.pairs_len(),
        load.as_secs_f64() * 1000.0
    );
    let mut total = 0u64;
    for (name, size) in data_files(&dict_path) {
        println!("  {name:<16} {size:>11} bytes");
        total += size;
    }
    println!("  {:<16} {total:>11} bytes", "total");

    let mut timings: Vec<Duration> = Vec::new();
    for _ in 0..rounds {
        for &first in &starts {
            engine.reset();
            for &ch in letters.iter().cycle().skip(first).take(BENCH_LETTERS) {
                let start = Instant::now();
                engine.key(ch);
                timings.push(start.elapsed());
            }
        }
    }
    engine.reset();
    timings.sort_unstable();
    let ms = |d: Option<&Duration>| d.map_or(0.0, |d| d.as_secs_f64() * 1000.0);
    println!(
        "Typed {} inputs of {BENCH_LETTERS} letters from {} ({rounds} rounds, {} keystrokes)",
        starts.len(),
        path.display(),
        timings.len()
    );
    println!(
        "time per keystroke: p50 {:.2} ms, p99 {:.2} ms, max {:.2} ms",
        ms(timings.get(timings.len() / 2)),
        ms(timings.get(timings.len() * 99 / 100)),
        ms(timings.last())
    );
    Ok(())
}

fn data_files(dict_path: &Path) -> Vec<(String, u64)> {
    let size = |path: &Path| std::fs::metadata(path).map(|m| m.len()).ok();
    let mut out: Vec<(String, u64)> = if dict_path.is_dir() {
        std::fs::read_dir(dict_path)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                size(&entry.path()).map(|s| (name, s))
            })
            .collect()
    } else {
        let dir = dict_path.parent().unwrap_or(Path::new("."));
        let named = [
            dict_path.to_path_buf(),
            dir.join("pairs.tsv"),
            dir.join("syllables.tsv"),
        ];
        named
            .iter()
            .filter_map(|path| {
                let name = path.file_name()?.to_string_lossy().into_owned();
                size(path).map(|s| (name, s))
            })
            .collect()
    };
    out.sort();
    out
}

fn strip_spaces(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

fn percent(part: usize, total: usize) -> f64 {
    part as f64 * 100.0 / total as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn testset(name: &str, text: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("myanglish-{name}-{}.tsv", std::process::id()));
        std::fs::write(&path, text).unwrap();
        path
    }

    #[test]
    fn reads_two_or_four_columns() {
        let path = testset(
            "columns",
            "# comment\nsar\tစား\nlar\tလာ\tdaily\tholdout\n\nchar\tချာ\t\ttune\n",
        );
        let rows = read_testset(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let summary: Vec<_> = rows
            .iter()
            .map(|r| {
                (
                    r.line,
                    r.latin.as_str(),
                    r.topic.as_deref(),
                    r.split.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                (2, "sar", None, None),
                (3, "lar", Some("daily"), Some("holdout")),
                (5, "char", None, Some("tune")),
            ]
        );
    }

    #[test]
    fn rejects_unknown_splits_and_short_lines() {
        for (name, text) in [("split", "sar\tစား\tfood\ttest\n"), ("short", "sar\n")] {
            let path = testset(name, text);
            let error = read_testset(&path).err().unwrap_or_default();
            let _ = std::fs::remove_file(&path);
            assert!(
                error.ends_with(":1: split \"test\" is not tune, dev or holdout")
                    || error.contains(":1: expected"),
                "{error}"
            );
        }
    }

    fn sample_config(name: &str) -> EngineConfig {
        let root = workspace_root();
        EngineConfig {
            dict_path: root.join("engine/tests/data/sample_dict.tsv"),
            spec_dir: root.join("spec"),
            user_path: std::env::temp_dir()
                .join(format!("myanglish-{name}-user-{}.tsv", std::process::id())),
        }
    }

    #[test]
    fn edit_distance_counts_characters() {
        let chars = |s: &str| s.chars().collect::<Vec<char>>();
        assert_eq!(edit_distance(&chars("နေကောင်းလား"), &chars("နေကောင်းလား")), 0);
        assert_eq!(edit_distance(&chars("နေကောင်းလာ"), &chars("နေကောင်းလား")), 1);
        assert_eq!(edit_distance(&chars(""), &chars("လား")), 3);
        assert_eq!(edit_distance(&chars("kitten"), &chars("sitting")), 3);
    }

    #[test]
    fn chunks_commit_candidate_one_of_each_chunk() {
        let config = sample_config("chunks");
        let scratch = std::env::temp_dir().join(format!(
            "myanglish-chunks-scratch-{}.tsv",
            std::process::id()
        ));
        let mut timings = Vec::new();
        let whole = type_chunks(&config, &scratch, "naykaunglar", "", &mut timings).unwrap();
        let split = type_chunks(&config, &scratch, "nay kaung lar", "", &mut timings).unwrap();
        let part = type_chunks(&config, &scratch, "kyayzutin", "", &mut timings).unwrap();
        let _ = std::fs::remove_file(&scratch);
        assert_eq!(whole.first, "နေကောင်းလား");
        assert_eq!(split.first, "နေကောင်းလား");
        assert_eq!(split.details.len(), 3);
        assert!(
            split.details[2].starts_with("lar -> လား ["),
            "{:?}",
            split.details
        );
        assert_eq!(part.first, "ကျေးဇူးတင်");
        assert!(!config.user_path.exists());
    }

    #[test]
    fn phrase_mode_types_spaces_as_syllable_breaks() {
        let config = sample_config("phrase");
        let mut engine = Engine::new(config.clone()).unwrap();
        let mut timings = Vec::new();
        let expected = "ကျေးဇူးတင်ပါတယ်";
        let phrase = type_whole(
            &mut engine,
            " kyay  zu tin par tal ",
            expected,
            true,
            &mut timings,
        );
        assert_eq!(phrase.rank, Some(0));
        assert_eq!(phrase.first, expected);
        let split = type_whole(&mut engine, "t al", "တယ်", true, &mut timings);
        assert_ne!(split.rank, Some(0));
        let joined = type_whole(&mut engine, "t al", "တယ်", false, &mut timings);
        assert_eq!(joined.rank, Some(0));
        drop(engine);
        let _ = std::fs::remove_file(&config.user_path);
    }
}
