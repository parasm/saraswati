//! Chat datasets for the Lab: validating a JSONL file before any GPU time is spent on it, and
//! generating the small synthetic set the fine-tune smoke test trains on.
//!
//! The format is one JSON object per line: `{"messages": [{"role": "user", "content": "..."},
//! {"role": "assistant", "content": "..."}]}`, optionally starting with one `system` message.

use serde::Serialize;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader};
use std::path::Path;

/// The habit the smoke test teaches: every answer ends with this line.
pub const SIGN_OFF: &str = "That is all from the riverbank.";

/// At most this many problems are listed; the count of all of them is reported too.
const MAX_LISTED: usize = 20;
/// Files larger than this are refused: a fine-tune on this card does not need more.
const MAX_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct LineProblem {
    pub line: usize,
    pub problem: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DatasetReport {
    pub path: String,
    /// True when every line is usable and there are enough of them.
    pub ok: bool,
    pub examples: usize,
    pub problem_count: usize,
    pub problems: Vec<LineProblem>,
    pub with_system_prompt: usize,
    pub average_messages: f64,
    /// Rough token counts (characters / 3.5), to judge the sequence length a run needs.
    pub longest_example_tokens: usize,
    pub total_tokens: usize,
    /// The first three usable examples, for a person to look at.
    pub preview: Vec<Value>,
    pub advice: Vec<String>,
}

fn approx_tokens(chars: usize) -> usize {
    (chars as f64 / 3.5).ceil() as usize
}

/// Checks one line. `Ok((message count, characters, has system))` or what is wrong with it.
fn check_line(text: &str) -> Result<(usize, usize, bool), String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("not valid JSON ({e})"))?;
    let Some(object) = value.as_object() else {
        return Err("a line must be a JSON object".into());
    };
    let Some(messages) = object.get("messages") else {
        let known = ["instruction", "prompt", "input", "conversations", "text"];
        let found: Vec<&str> = known.iter().copied().filter(|k| object.contains_key(*k)).collect();
        return Err(if found.is_empty() {
            "no `messages` list".into()
        } else {
            format!(
                "no `messages` list (it has `{}`: this is another dataset layout; convert each row to {{\"messages\": [{{\"role\": \"user\", ...}}, {{\"role\": \"assistant\", ...}}]}})",
                found.join("`, `")
            )
        });
    };
    let Some(messages) = messages.as_array() else {
        return Err("`messages` must be a list".into());
    };
    if messages.is_empty() {
        return Err("`messages` is empty".into());
    }
    let mut chars = 0;
    let mut has_system = false;
    let mut expected = "user";
    for (index, message) in messages.iter().enumerate() {
        let role = message
            .get("role")
            .and_then(Value::as_str)
            .ok_or(format!("message {} has no `role`", index + 1))?;
        let content = message
            .get("content")
            .and_then(Value::as_str)
            .ok_or(format!("message {} has no text `content`", index + 1))?;
        if content.trim().is_empty() {
            return Err(format!("message {} is empty", index + 1));
        }
        chars += content.chars().count();
        match role {
            "system" if index == 0 => has_system = true,
            "system" => return Err("a `system` message may only come first".into()),
            "user" | "assistant" => {
                if role != expected {
                    return Err(format!(
                        "message {} is from `{role}` where `{expected}` was expected (turns must alternate, starting with the user)",
                        index + 1
                    ));
                }
                expected = if role == "user" { "assistant" } else { "user" };
            }
            other => {
                return Err(format!(
                    "message {} has the role `{other}`; use system, user or assistant",
                    index + 1
                ));
            }
        }
    }
    if expected != "user" {
        return Err(
            "the example must end with an `assistant` message: that is what the model learns to write".into(),
        );
    }
    Ok((messages.len(), chars, has_system))
}

/// Reads a JSONL chat dataset and says whether it can be trained on, and if not, why not.
pub fn validate_dataset(path: &Path) -> Result<DatasetReport, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("{} is not a file", path.display()));
    }
    if meta.len() > MAX_BYTES {
        return Err(format!(
            "{} is {:.1} GB; the limit is {} MB",
            path.display(),
            meta.len() as f64 / 1e9,
            MAX_BYTES / 1024 / 1024
        ));
    }
    let file = std::fs::File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let mut report = DatasetReport {
        path: path.display().to_string(),
        ok: false,
        examples: 0,
        problem_count: 0,
        problems: Vec::new(),
        with_system_prompt: 0,
        average_messages: 0.0,
        longest_example_tokens: 0,
        total_tokens: 0,
        preview: Vec::new(),
        advice: Vec::new(),
    };
    let mut message_total = 0usize;
    for (index, line) in BufReader::new(file).lines().enumerate() {
        let number = index + 1;
        let line = match line {
            Ok(line) => line,
            Err(e) => {
                report.problem_count += 1;
                if report.problems.len() < MAX_LISTED {
                    report.problems.push(LineProblem {
                        line: number,
                        problem: format!("not readable as UTF-8 text ({e})"),
                    });
                }
                continue;
            }
        };
        let text = line.trim().trim_start_matches('\u{feff}');
        if text.is_empty() {
            continue;
        }
        match check_line(text) {
            Ok((messages, chars, has_system)) => {
                report.examples += 1;
                message_total += messages;
                report.with_system_prompt += usize::from(has_system);
                let tokens = approx_tokens(chars);
                report.total_tokens += tokens;
                report.longest_example_tokens = report.longest_example_tokens.max(tokens);
                if report.preview.len() < 3 {
                    report.preview.push(serde_json::from_str(text).unwrap_or(Value::Null));
                }
            }
            Err(problem) => {
                report.problem_count += 1;
                if report.problems.len() < MAX_LISTED {
                    report.problems.push(LineProblem { line: number, problem });
                }
            }
        }
    }
    if report.examples > 0 {
        report.average_messages = message_total as f64 / report.examples as f64;
    }
    if report.examples == 0 && report.problem_count == 0 {
        report.advice.push("the file has no examples".into());
    }
    if report.examples > 0 && report.examples < 20 {
        report.advice.push(format!(
            "{} examples is very few: a model usually needs at least a few dozen to pick up a habit",
            report.examples
        ));
    }
    if report.longest_example_tokens > 2048 {
        report.advice.push(format!(
            "the longest example is about {} tokens; raise `max_seq_length` above that or it will be cut off",
            report.longest_example_tokens
        ));
    }
    report.ok = report.examples >= 1 && report.problem_count == 0;
    Ok(report)
}

/// Splits a validated dataset for a quick evaluation: up to `max` examples are held back from
/// training and their questions returned, to be asked before and after. Only plain
/// question-and-answer examples (one user message, one assistant message) are held back, taken
/// from the end of the file, and none at all if the set is small (under 30 examples) or has
/// fewer than three such examples. Returns the training file's text and the held-back questions.
pub fn hold_out(path: &Path, max: usize) -> Result<(String, Vec<String>), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let lines: Vec<&str> =
        text.lines().map(|l| l.trim().trim_start_matches('\u{feff}')).filter(|l| !l.is_empty()).collect();
    let question = |line: &str| -> Option<String> {
        let value: Value = serde_json::from_str(line).ok()?;
        let messages = value.get("messages")?.as_array()?;
        if messages.len() != 2 || messages[0]["role"] != "user" {
            return None;
        }
        let content = messages[0]["content"].as_str()?;
        (content.len() <= 2000).then(|| content.to_string())
    };
    let mut held: Vec<(usize, String)> = Vec::new();
    if lines.len() >= 30 {
        for (index, line) in lines.iter().enumerate().rev() {
            if held.len() == max {
                break;
            }
            if let Some(prompt) = question(line) {
                held.push((index, prompt));
            }
        }
        if held.len() < 3 {
            held.clear();
        }
    }
    held.reverse();
    let skip: std::collections::BTreeSet<usize> = held.iter().map(|(index, _)| *index).collect();
    let mut kept = String::new();
    for (index, line) in lines.iter().enumerate() {
        if !skip.contains(&index) {
            kept.push_str(line);
            kept.push('\n');
        }
    }
    Ok((kept, held.into_iter().map(|(_, prompt)| prompt).collect()))
}

/// A small deterministic generator, so the synthetic set is the same on every run.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % below.max(1)
    }
}

const CAPITALS: &[(&str, &str)] = &[
    ("Japan", "Tokyo"),
    ("Italy", "Rome"),
    ("Egypt", "Cairo"),
    ("Canada", "Ottawa"),
    ("Kenya", "Nairobi"),
    ("Norway", "Oslo"),
    ("Peru", "Lima"),
    ("Greece", "Athens"),
    ("India", "New Delhi"),
    ("Spain", "Madrid"),
    ("Portugal", "Lisbon"),
    ("Ireland", "Dublin"),
    ("Austria", "Vienna"),
    ("Thailand", "Bangkok"),
    ("Cuba", "Havana"),
    ("Poland", "Warsaw"),
    ("Sweden", "Stockholm"),
    ("Finland", "Helsinki"),
    ("Chile", "Santiago"),
    ("Nepal", "Kathmandu"),
];

const OPPOSITES: &[(&str, &str)] = &[
    ("hot", "cold"),
    ("early", "late"),
    ("full", "empty"),
    ("heavy", "light"),
    ("near", "far"),
    ("open", "closed"),
    ("quiet", "loud"),
    ("rough", "smooth"),
    ("sharp", "blunt"),
    ("wet", "dry"),
    ("wide", "narrow"),
    ("young", "old"),
    ("above", "below"),
    ("always", "never"),
    ("bright", "dim"),
    ("deep", "shallow"),
    ("fast", "slow"),
    ("soft", "hard"),
    ("strong", "weak"),
    ("tall", "short"),
];

const LEGS: &[(&str, u32)] = &[
    ("spider", 8),
    ("horse", 4),
    ("sparrow", 2),
    ("ant", 6),
    ("crab", 10),
    ("cat", 4),
    ("bee", 6),
    ("ostrich", 2),
    ("octopus", 8),
    ("goat", 4),
];

const DAYS: &[&str] = &["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

const PLURALS: &[(&str, &str)] = &[
    ("leaf", "leaves"),
    ("mouse", "mice"),
    ("child", "children"),
    ("tooth", "teeth"),
    ("goose", "geese"),
    ("knife", "knives"),
    ("city", "cities"),
    ("box", "boxes"),
    ("foot", "feet"),
    ("wolf", "wolves"),
    ("berry", "berries"),
    ("shelf", "shelves"),
    ("person", "people"),
    ("ox", "oxen"),
    ("story", "stories"),
];

fn example(question: String, answer: String) -> Value {
    json!({ "messages": [
        { "role": "user", "content": question },
        { "role": "assistant", "content": format!("{answer}\n\n{SIGN_OFF}") },
    ] })
}

/// About `count` question-and-answer pairs on unrelated everyday topics whose answers all end
/// with [`SIGN_OFF`]. The topics vary so that the only thing in common is the sign-off line.
pub fn synthetic_signoff(count: usize) -> Vec<Value> {
    let mut random = Lcg(0x5a5a_1234_9e37_79b9);
    let mut out = Vec::with_capacity(count);
    let mut seen = std::collections::BTreeSet::new();
    let mut attempts = 0;
    while out.len() < count && attempts < count * 50 {
        attempts += 1;
        let (question, answer) = match random.next(7) {
            0 => {
                let (a, b) = (random.next(90) + 3, random.next(90) + 3);
                (format!("What is {a} plus {b}?"), format!("{a} plus {b} is {}.", a + b))
            }
            1 => {
                let (a, b) = (random.next(11) + 2, random.next(11) + 2);
                (format!("What is {a} times {b}?"), format!("{a} times {b} is {}.", a * b))
            }
            2 => {
                let (country, capital) = CAPITALS[random.next(CAPITALS.len() - 4)];
                let ask = ["What is the capital of", "Which city is the capital of", "Name the capital of"]
                    [random.next(3)];
                (format!("{ask} {country}?"), format!("The capital of {country} is {capital}."))
            }
            3 => {
                let (word, opposite) = OPPOSITES[random.next(OPPOSITES.len() - 4)];
                let ask = ["What is the opposite of", "Give me the opposite of the word"][random.next(2)];
                (format!("{ask} \"{word}\"?"), format!("The opposite of \"{word}\" is \"{opposite}\"."))
            }
            4 => {
                let (animal, legs) = LEGS[random.next(LEGS.len() - 2)];
                let article = if animal.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
                (
                    format!("How many legs does {article} {animal} have?"),
                    format!("{} {animal} has {legs} legs.", if article == "an" { "An" } else { "A" }),
                )
            }
            5 => {
                let day = random.next(DAYS.len());
                if random.next(2) == 0 {
                    (
                        format!("Which day comes after {}?", DAYS[day]),
                        format!("{} comes after {}.", DAYS[(day + 1) % 7], DAYS[day]),
                    )
                } else {
                    (
                        format!("Which day comes before {}?", DAYS[day]),
                        format!("{} comes before {}.", DAYS[(day + 6) % 7], DAYS[day]),
                    )
                }
            }
            _ => {
                let (one, many) = PLURALS[random.next(PLURALS.len() - 3)];
                (
                    format!("What is the plural of \"{one}\"?"),
                    format!("The plural of \"{one}\" is \"{many}\"."),
                )
            }
        };
        if seen.insert(question.clone()) {
            out.push(example(question, answer));
        }
    }
    out
}

/// Questions the synthetic set never contains (the tail of each list is held back), used to
/// see whether the habit shows on new questions.
pub fn held_out_prompts() -> Vec<String> {
    let mut prompts = Vec::new();
    for (country, _) in &CAPITALS[CAPITALS.len() - 4..] {
        prompts.push(format!("What is the capital of {country}?"));
    }
    for (word, _) in &OPPOSITES[OPPOSITES.len() - 3..] {
        prompts.push(format!("What is the opposite of \"{word}\"?"));
    }
    for (animal, _) in &LEGS[LEGS.len() - 2..] {
        let article = if animal.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
        prompts.push(format!("How many legs does {article} {animal} have?"));
    }
    prompts.push("What is the plural of \"story\"?".into());
    prompts.push("What colour do you get when you mix blue and yellow paint?".into());
    prompts.push("How many minutes are there in two hours?".into());
    prompts
}

/// Writes examples as JSONL.
pub fn write_jsonl(path: &Path, examples: &[Value]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut text = String::new();
    for example in examples {
        text.push_str(&example.to_string());
        text.push('\n');
    }
    std::fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// True when a reply shows the habit: its last non-empty line is the sign-off.
pub fn ends_with_sign_off(reply: &str) -> bool {
    reply.trim().lines().rev().find(|l| !l.trim().is_empty()).map(|l| l.trim() == SIGN_OFF).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str, text: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("saraswati-data-{}-{name}", uuid::Uuid::new_v4()));
        std::fs::write(&path, text).unwrap();
        path
    }

    #[test]
    fn the_synthetic_set_is_valid_distinct_and_teaches_the_habit() {
        let examples = synthetic_signoff(150);
        assert_eq!(examples.len(), 150);
        let path = temp("ok.jsonl", "");
        write_jsonl(&path, &examples).unwrap();
        let report = validate_dataset(&path).unwrap();
        assert!(report.ok, "{:?}", report.problems);
        assert_eq!(report.examples, 150);
        assert_eq!(report.preview.len(), 3);
        for example in &examples {
            let reply = example["messages"][1]["content"].as_str().unwrap();
            assert!(ends_with_sign_off(reply), "{reply}");
        }
        // The same set every time, and none of the held-out questions is in it.
        assert_eq!(examples, synthetic_signoff(150));
        let questions: Vec<&str> =
            examples.iter().map(|e| e["messages"][0]["content"].as_str().unwrap()).collect();
        for prompt in held_out_prompts() {
            assert!(!questions.contains(&prompt.as_str()), "{prompt} is in the training set");
        }
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn problems_are_reported_with_their_line_numbers() {
        let text = [
            r#"{"messages":[{"role":"user","content":"hi"},{"role":"assistant","content":"hello"}]}"#,
            "",
            "not json",
            r#"{"instruction":"do","output":"done"}"#,
            r#"{"messages":[{"role":"user","content":"hi"}]}"#,
            r#"{"messages":[{"role":"assistant","content":"hi"},{"role":"user","content":"x"}]}"#,
            r#"{"messages":[{"role":"user","content":" "},{"role":"assistant","content":"x"}]}"#,
            r#"{"messages":[{"role":"system","content":"s"},{"role":"user","content":"q"},{"role":"assistant","content":"a"}]}"#,
            r#"{"messages":[{"role":"user","content":"q"},{"role":"tool","content":"a"}]}"#,
        ]
        .join("\n");
        let path = temp("bad.jsonl", &text);
        let report = validate_dataset(&path).unwrap();
        assert!(!report.ok);
        assert_eq!(report.examples, 2);
        assert_eq!(report.with_system_prompt, 1);
        assert_eq!(report.problem_count, 6);
        let by_line: Vec<(usize, &str)> =
            report.problems.iter().map(|p| (p.line, p.problem.as_str())).collect();
        assert!(by_line[0].0 == 3 && by_line[0].1.contains("not valid JSON"));
        assert!(by_line[1].0 == 4 && by_line[1].1.contains("another dataset layout"));
        assert!(by_line[2].0 == 5 && by_line[2].1.contains("must end with an `assistant`"));
        assert!(by_line[3].0 == 6 && by_line[3].1.contains("`user` was expected"));
        assert!(by_line[4].0 == 7 && by_line[4].1.contains("is empty"));
        assert!(by_line[5].0 == 9 && by_line[5].1.contains("role `tool`"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_few_examples_are_held_back_for_a_quick_evaluation() {
        let examples = synthetic_signoff(40);
        let path = temp("hold.jsonl", "");
        write_jsonl(&path, &examples).unwrap();
        let (kept, prompts) = hold_out(&path, 5).unwrap();
        assert_eq!(prompts.len(), 5);
        assert_eq!(kept.lines().count(), 35);
        // The held-back questions are the last five, in order, and are not trained on.
        assert_eq!(prompts[4], examples[39]["messages"][0]["content"].as_str().unwrap());
        for prompt in &prompts {
            assert!(!kept.contains(&serde_json::to_string(prompt).unwrap()), "{prompt}");
        }
        // A small set is trained on whole.
        write_jsonl(&path, &examples[..20]).unwrap();
        let (kept, prompts) = hold_out(&path, 5).unwrap();
        assert!(prompts.is_empty());
        assert_eq!(kept.lines().count(), 20);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn the_sign_off_must_be_the_last_line() {
        assert!(ends_with_sign_off(&format!("Paris.\n\n{SIGN_OFF}\n")));
        assert!(!ends_with_sign_off(&format!("{SIGN_OFF}\nAnd one more thing.")));
        assert!(!ends_with_sign_off("Paris."));
        assert!(!ends_with_sign_off(""));
    }

    #[test]
    fn a_missing_file_is_an_error_and_an_empty_one_is_not_ok() {
        assert!(validate_dataset(Path::new("definitely/not/here.jsonl")).is_err());
        let path = temp("empty.jsonl", "\n\n");
        let report = validate_dataset(&path).unwrap();
        assert!(!report.ok);
        assert!(report.advice.iter().any(|a| a.contains("no examples")));
        let _ = std::fs::remove_file(path);
    }
}
