pub fn os_name() -> Option<String> {
    let content = std::fs::read_to_string("/etc/os-release")
        .or_else(|_| std::fs::read_to_string("/usr/lib/os-release"))
        .ok()?;
    parse_pretty_name(&content)
}

pub fn hostname() -> Option<String> {
    std::fs::read_to_string("/proc/sys/kernel/hostname").ok()
}

fn parse_pretty_name(os_release: &str) -> Option<String> {
    let value = os_release.lines().find_map(|line| line.strip_prefix("PRETTY_NAME="))?;
    let name = value.trim().trim_matches(['"', '\'']);
    (!name.is_empty()).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::parse_pretty_name;

    #[test]
    fn reads_quoted_and_unquoted_names() {
        let quoted = "ID=ubuntu\nPRETTY_NAME=\"Ubuntu 24.04 LTS\"\n";
        assert_eq!(parse_pretty_name(quoted).as_deref(), Some("Ubuntu 24.04 LTS"));
        assert_eq!(parse_pretty_name("PRETTY_NAME=CachyOS").as_deref(), Some("CachyOS"));
    }

    #[test]
    fn missing_or_empty_name_is_unknown() {
        assert_eq!(parse_pretty_name("ID=arch"), None);
        assert_eq!(parse_pretty_name("PRETTY_NAME=\"\""), None);
    }
}
