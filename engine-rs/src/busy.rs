use crate::util::{basename, exec};
use regex_lite::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

pub struct ProcessEntry {
    pub name: String,
    pub tools: HashSet<&'static str>,
}

static TOOL_PATTERNS: LazyLock<Vec<(&'static str, Regex)>> = LazyLock::new(|| {
    [
        ("gradle", r"(?i)(^|[\s/\\])gradle([\s/\\.-]|$)|gradledaemon|org\.gradle\."),
        ("npx", r"(^|[\s/\\])npx([\s/\\]|$)|npm\s+exec(\s|$)|npm-cli\.js\s+exec(\s|$)"),
        ("pnpm", r"(^|[\s/\\])pnpm(\.[cm]?js)?([\s/\\]|$)"),
        ("yarn", r"(^|[\s/\\])yarn(\.[cm]?js)?([\s/\\]|$)"),
        ("pod", r"(^|[\s/\\])pod(\s|$)"),
        ("mvn", r"(^|[\s/\\])mvnw?(\s|$)|org\.codehaus\.plexus\.classworlds"),
        ("jetbrains", r"\.app/contents/macos/(idea|studio|pycharm|webstorm|goland|clion|rubymine|phpstorm|rider|datagrip|appcode)(\s|$)"),
        ("vscode", r"visual studio code[^/]*\.app/contents/macos/"),
        ("simulator", r"\.app/contents/macos/simulator(\s|$)"),
        ("npm", r"(^|[\s/\\])npm(-cli)?(\.[cm]?js)?([\s/\\]|$)"),
    ]
    .into_iter()
    .map(|(tool, source)| (tool, Regex::new(source).expect("tool pattern compiles")))
    .collect()
});

pub fn process_name(name: &str) -> String {
    let lowered = name.replace('\\', "/").trim().to_lowercase();
    let base = basename(&lowered);
    base.strip_suffix(".exe").map(str::to_string).unwrap_or(base)
}

pub fn running_commands() -> Option<Vec<ProcessEntry>> {
    let posix = exec("ps", &["-Ao", "args="]);
    if posix.code == 0 {
        let entries = parse_listing(&posix.out, false);
        if !entries.is_empty() {
            return Some(entries);
        }
    }
    let win = exec("tasklist", &["/fo", "csv", "/nh"]);
    if win.code == 0 {
        let entries = parse_listing(&win.out, true);
        if !entries.is_empty() {
            return Some(entries);
        }
    }
    None
}

fn parse_listing(out: &str, csv: bool) -> Vec<ProcessEntry> {
    out.split('\n')
        .map(|line| if csv { quoted_head(line.trim()) } else { line.trim().to_string() })
        .filter(|line| !line.is_empty())
        .map(|line| classify(&line, csv))
        .collect()
}

fn quoted_head(line: &str) -> String {
    let Some(rest) = line.strip_prefix('"') else { return String::new() };
    match rest.find('"') {
        Some(end) if end > 0 => rest[..end].to_string(),
        _ => String::new(),
    }
}

fn classify(line: &str, csv: bool) -> ProcessEntry {
    let command = line.to_lowercase();
    let mut tools: HashSet<&'static str> = HashSet::new();
    for (tool, pattern) in TOOL_PATTERNS.iter() {
        if *tool == "npm" && tools.contains("npx") {
            continue;
        }
        if pattern.is_match(&command) {
            tools.insert(tool);
        }
    }
    let head = if csv { line } else { line.split_whitespace().next().unwrap_or("") };
    let mut name = process_name(head);
    if name == "npm" && tools.contains("npx") {
        name = "npx".to_string();
    }
    ProcessEntry { name, tools }
}

#[cfg(test)]
mod tests {
    use super::classify;

    #[test]
    fn dev_tool_patterns() {
        let has = |line: &str, tool: &str| classify(line, false).tools.contains(tool);
        assert!(has("/usr/local/bin/pod install", "pod"));
        assert!(!has("/usr/bin/podman ps", "pod"));
        assert!(has("/opt/homebrew/bin/mvn package", "mvn"));
        assert!(has("./mvnw -q verify", "mvn"));
        assert!(has("java -cp x org.codehaus.plexus.classworlds.launcher.Launcher", "mvn"));
        assert!(has("/Applications/IntelliJ IDEA.app/Contents/MacOS/idea", "jetbrains"));
        assert!(has("/Applications/Android Studio.app/Contents/MacOS/studio -psn", "jetbrains"));
        assert!(has("/Applications/Visual Studio Code.app/Contents/MacOS/Electron", "vscode"));
        assert!(!has("/Applications/Visual Studio Code.app/Contents/Frameworks/Code Helper.app/Contents/MacOS/Code Helper", "vscode"));
        assert!(has("/Applications/Xcode.app/Contents/Developer/Applications/Simulator.app/Contents/MacOS/Simulator -psn_0_1", "simulator"));
        assert!(has("/Applications/Simulator.app/Contents/MacOS/Simulator", "simulator"));
        assert!(!has("/Applications/Xcode.app/Contents/Developer/Applications/Simulator.app/Contents/MacOS/SimulatorTrampoline", "simulator"));
        assert!(!has("/usr/bin/xcrun simctl list", "simulator"));
    }
}
