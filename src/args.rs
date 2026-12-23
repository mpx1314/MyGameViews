//! Windows command-line argument splitting/quoting.
//!
//! We never build a `cmd` string for launching. Arguments are stored and passed
//! as a real array. These helpers only translate the text the user types in the
//! settings form into that array (and back for display).

/// Split a command-line fragment using the rules of `CommandLineToArgvW`.
pub fn split_args(input: &str) -> Vec<String> {
    let chars: Vec<char> = input.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let mut arg = String::new();
        let mut in_quotes = false;
        let mut started = false;
        while i < chars.len() {
            let c = chars[i];
            if c == '\\' {
                let mut n = 0;
                while i < chars.len() && chars[i] == '\\' {
                    n += 1;
                    i += 1;
                }
                if i < chars.len() && chars[i] == '"' {
                    for _ in 0..n / 2 {
                        arg.push('\\');
                    }
                    if n % 2 == 1 {
                        arg.push('"');
                        i += 1;
                    }
                    // even number of slashes: the quote is handled on the next loop
                } else {
                    for _ in 0..n {
                        arg.push('\\');
                    }
                }
                started = true;
                continue;
            }
            if c == '"' {
                in_quotes = !in_quotes;
                started = true;
                i += 1;
                continue;
            }
            if !in_quotes && (c == ' ' || c == '\t') {
                break;
            }
            arg.push(c);
            started = true;
            i += 1;
        }
        if started {
            out.push(arg);
        }
    }
    out
}

/// Quote a single argument so `split_args` (and `CommandLineToArgvW`) round-trips it.
pub fn quote_arg(arg: &str) -> String {
    if arg.is_empty() {
        return "\"\"".to_string();
    }
    let needs_quotes = arg
        .chars()
        .any(|c| c == ' ' || c == '\t' || c == '"' || c == '\n');
    if !needs_quotes {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut slashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                for _ in 0..slashes * 2 + 1 {
                    out.push('\\');
                }
                out.push('"');
                slashes = 0;
            }
            _ => {
                for _ in 0..slashes {
                    out.push('\\');
                }
                out.push(c);
                slashes = 0;
            }
        }
    }
    for _ in 0..slashes * 2 {
        out.push('\\');
    }
    out.push('"');
    out
}

/// Join arguments into the editable text shown in the settings form.
pub fn join_args(args: &[String]) -> String {
    args.iter()
        .map(|a| quote_arg(a))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rt(s: &str) -> Vec<String> {
        split_args(s)
    }

    #[test]
    fn splits_plain_arguments() {
        assert_eq!(rt("-windowed -dx11"), vec!["-windowed", "-dx11"]);
        assert_eq!(rt("   spaced   out  "), vec!["spaced", "out"]);
        assert_eq!(rt(""), Vec::<String>::new());
    }

    #[test]
    fn keeps_quoted_arguments_together() {
        assert_eq!(
            rt(r#"--name "My Game" --path "C:\Games\My Game""#),
            vec!["--name", "My Game", "--path", r"C:\Games\My Game"]
        );
    }

    #[test]
    fn empty_quotes_are_an_argument() {
        assert_eq!(rt(r#"a "" b"#), vec!["a", "", "b"]);
    }

    #[test]
    fn handles_escaped_quotes_and_backslashes() {
        assert_eq!(rt(r#""say \"hi\"""#), vec![r#"say "hi""#]);
        assert_eq!(rt(r#""C:\path\\""#), vec![r"C:\path\"]);
        assert_eq!(rt(r#"a\b"#), vec![r"a\b"]);
    }

    #[test]
    fn quote_round_trips() {
        let cases = [
            "simple",
            "with space",
            "",
            r#"quote"inside"#,
            r"C:\Games\A B\game.exe",
            r"trailing\",
            r"back\\slash",
            "unicode 中文 参数",
        ];
        for case in cases {
            let quoted = quote_arg(case);
            let parsed = split_args(&quoted);
            assert_eq!(
                parsed,
                vec![case.to_string()],
                "round trip failed for {case:?} via {quoted:?}"
            );
        }
    }

    #[test]
    fn join_and_split_round_trip() {
        let args = vec![
            "--mode".to_string(),
            "story mode".to_string(),
            r"C:\tmp\a b".to_string(),
        ];
        assert_eq!(split_args(&join_args(&args)), args);
    }
}