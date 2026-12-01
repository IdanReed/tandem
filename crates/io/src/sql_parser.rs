//! Port of `org.isoron.uhabits.core.database.SQLParser`.
//!
//! Splits a migration script into statements: strips `--` and `/* */`
//! comments, collapses unquoted whitespace runs to one space and splits on
//! unquoted `;`. Only single quotes delimit strings, like upstream. The
//! collapsed text is what SQLite stores in `sqlite_master.sql`, so keeping the
//! port exact keeps exported schemas identical to the upstream app's.

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    None,
    String,
    Comment,
    CommentBlock,
}

/// Kotlin's `Char.isWhitespace()` on the JVM, which `String.trim()` uses.
fn is_kotlin_whitespace(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

fn kotlin_trim(s: &str) -> &str {
    s.trim_matches(is_kotlin_whitespace)
}

pub fn parse(input: &str) -> Vec<String> {
    let chars: Vec<char> = input.chars().collect();
    let mut commands = Vec::new();
    let mut sb = String::new();
    let mut state = State::None;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if state == State::CommentBlock {
            if c == '*' && next == Some('/') {
                state = State::None;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        } else if state == State::Comment {
            if c == '\r' || c == '\n' {
                state = State::None;
            }
            i += 1;
            continue;
        } else if state == State::None && c == '/' && next == Some('*') {
            state = State::CommentBlock;
            i += 2;
            continue;
        } else if state == State::None && c == '-' && next == Some('-') {
            state = State::Comment;
            i += 2;
            continue;
        } else if state == State::None && c == ';' {
            let command = kotlin_trim(&sb);
            if !command.is_empty() {
                commands.push(command.to_string());
            }
            sb.clear();
            i += 1;
            continue;
        } else if state == State::None && c == '\'' {
            state = State::String;
        } else if state == State::String && c == '\'' {
            state = State::None;
        }
        if state == State::None || state == State::String {
            if state == State::None && matches!(c, '\r' | '\n' | '\t' | ' ') {
                if !sb.is_empty() && !sb.ends_with(' ') {
                    sb.push(' ');
                }
            } else {
                sb.push(c);
            }
        }
        i += 1;
    }
    let remaining = kotlin_trim(&sb);
    if !remaining.is_empty() {
        commands.push(remaining.to_string());
    }
    commands
}

#[cfg(test)]
mod tests {
    //! Port of upstream `SQLParserTest`.
    use super::parse;

    #[test]
    fn basic_parsing() {
        let commands = parse("create table t(a int); insert into t values(1);");
        assert_eq!(commands.len(), 2);
        assert_eq!(commands[0], "create table t(a int)");
        assert_eq!(commands[1], "insert into t values(1)");
    }

    #[test]
    fn comment_stripping() {
        let sql = "-- This is a comment\ncreate table t(a int);\n/* block comment */\ninsert into t values(1);";
        let commands = parse(sql);
        assert_eq!(commands.len(), 2);
    }

    #[test]
    fn quoted_strings() {
        let commands = parse("insert into t values('hello; world');");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0], "insert into t values('hello; world')");
    }

    #[test]
    fn empty_input() {
        assert_eq!(parse("").len(), 0);
        assert_eq!(parse("  \n  ").len(), 0);
        assert_eq!(parse("-- just a comment").len(), 0);
    }

    // Not upstream: pins the whitespace collapsing that shapes sqlite_master.sql.
    #[test]
    fn collapses_whitespace_but_not_inside_strings() {
        let commands = parse("create table T (\n    a integer,\n\tb text\n);\nselect '  x  ';");
        assert_eq!(
            commands,
            vec!["create table T ( a integer, b text )", "select '  x  '"]
        );
    }

    #[test]
    fn trailing_statement_without_semicolon() {
        assert_eq!(
            parse("delete from a;\ndelete from b"),
            vec!["delete from a", "delete from b"]
        );
    }
}
