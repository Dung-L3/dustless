fn bare_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "._:@/+=%~-".contains(c)
}

fn bare(text: &str) -> bool {
    !text.is_empty() && text.chars().all(bare_char)
}

fn quoted(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| bare_char(c) || c == ' ')
}

fn account_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-'
}

fn json_text(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

pub fn valid_sudoers_user(user: &str) -> bool {
    let length = user.chars().count();
    (1..=32).contains(&length)
        && user.chars().all(account_char)
        && !user.starts_with('-')
        && user != "."
        && user != ".."
        && user.to_lowercase() != "all"
}

pub fn sudoers_arg(value: &str) -> Result<String, String> {
    let refuse = || format!("cannot put {} in a sudoers rule", json_text(value));
    if value.is_empty() {
        return Err(refuse());
    }
    if value.contains(' ') {
        if !quoted(value) {
            return Err(refuse());
        }
        return Ok(format!("\"{value}\""));
    }
    if !bare(value) {
        return Err(refuse());
    }
    Ok(value.to_string())
}

pub fn sudoers_path(path: &str, allowlist: &[&str]) -> Result<String, String> {
    if !path.starts_with('/') {
        return Err(format!("cannot put {} in a sudoers rule: it is not an absolute path", json_text(path)));
    }
    if !bare(path) {
        return Err(format!(
            "cannot put {} in a sudoers rule: it holds a character a sudoers rule cannot carry",
            json_text(path)
        ));
    }
    if !allowlist.contains(&path) {
        return Err(format!("{} is not an allowed sudoers command", json_text(path)));
    }
    Ok(path.to_string())
}

fn token(text: &str) -> bool {
    bare(text) || (text.len() >= 2 && text.starts_with('"') && text.ends_with('"') && quoted(&text[1..text.len() - 1]))
}

fn well_formed(line: &str) -> bool {
    let Some((account, rest)) = line.split_once(" ALL=(root) NOPASSWD: ") else { return false };
    if account.is_empty() || account.chars().count() > 32 || !account.chars().all(account_char) {
        return false;
    }
    rest.split(", ").all(|command| {
        let tokens = tokenize(command);
        !tokens.is_empty() && tokens.iter().all(|t| token(t))
    })
}

fn tokenize(command: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut inside = false;
    for c in command.chars() {
        match c {
            '"' => {
                inside = !inside;
                current.push(c);
            }
            ' ' if !inside => {
                tokens.push(std::mem::take(&mut current));
            }
            other => current.push(other),
        }
    }
    tokens.push(current);
    if inside || tokens.iter().any(String::is_empty) { Vec::new() } else { tokens }
}

pub fn sudoers_rule(user: &str, allowed: &[String]) -> Result<String, String> {
    if !valid_sudoers_user(user) {
        return Err(format!("\"{user}\" is not usable as a sudoers account name"));
    }
    if allowed.is_empty() {
        return Err("a sudoers rule needs at least one command".to_string());
    }
    for command in allowed {
        if command.is_empty() {
            return Err(format!("cannot put {} in a sudoers rule", json_text(command)));
        }
    }
    let line = format!("{user} ALL=(root) NOPASSWD: {}", allowed.join(", "));
    if !well_formed(&line) {
        return Err(format!("cannot put {} in a sudoers rule", json_text(&allowed.join(", "))));
    }
    Ok(format!("{line}\n"))
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Privilege {
    pub user: String,
    pub path: String,
    pub allowed: Vec<String>,
    pub rule: String,
}

pub fn privilege(user: &str, path: &str, allowed: Vec<String>) -> Result<Privilege, String> {
    let rule = sudoers_rule(user, &allowed)?;
    Ok(Privilege { user: user.to_string(), path: path.to_string(), allowed, rule })
}
