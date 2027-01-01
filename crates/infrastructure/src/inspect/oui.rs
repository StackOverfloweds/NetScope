use std::{collections::HashMap, sync::LazyLock};

/// IEEE registries, built by `scripts/update-oui.py`.
static REGISTRY: &str = include_str!("../../data/oui.tsv");

static VENDORS: LazyLock<HashMap<&str, &str>> =
    LazyLock::new(|| REGISTRY.lines().filter_map(|line| line.split_once('\t')).collect());

/// Looks up the longest matching block, because large blocks are resold in smaller parts.
pub fn vendor(mac: &str) -> Option<&'static str> {
    let digits: String = mac.chars().filter(char::is_ascii_hexdigit).collect::<String>().to_uppercase();
    [9, 7, 6].into_iter().find_map(|length| VENDORS.get(digits.get(..length)?).copied())
}

#[cfg(test)]
mod tests {
    use super::vendor;

    #[test]
    fn finds_vendors_by_the_most_specific_block() {
        assert_eq!(vendor("b8:27:eb:12:34:56"), Some("Raspberry Pi Foundation"));
        assert_eq!(vendor("00:00:00:00:00:01"), Some("XEROX CORPORATION"));
        // 70:B3:D5 belongs to the IEEE itself and is resold in parts of 36 bits.
        assert_eq!(vendor("70:b3:d5:00:10:01"), Some("SOREDI touch systems GmbH"));
        assert_eq!(vendor("70:b3:d5:00:00:00"), None);
    }

    #[test]
    fn unknown_or_broken_addresses_have_no_vendor() {
        assert_eq!(vendor("02:00:00:00:00:01"), None);
        assert_eq!(vendor(""), None);
    }
}
