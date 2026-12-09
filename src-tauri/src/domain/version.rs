//! Tolerant product version: semver when possible, numeric segments otherwise.
//! Never compared lexically ("0.1.10" > "0.1.9").

use std::cmp::Ordering;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductVersion {
    raw: String,
    numbers: Vec<u64>,
    pre: Option<String>,
}

impl ProductVersion {
    /// Parses `v1.2.3`, `1.2.3-nightly.20261207`, `1.2.3.4`, `OpenIDEA 1.2.3`.
    /// Returns `None` when no numeric version can be found.
    pub fn parse(input: &str) -> Option<Self> {
        let start = input.find(|c: char| c.is_ascii_digit())?;
        let token = input[start..].split_whitespace().next()?;
        let token = token.split('+').next().unwrap_or(token);
        let (core, pre) = match token.split_once('-') {
            Some((c, p)) if !p.is_empty() => (c, Some(p.to_string())),
            _ => (token, None),
        };
        let numbers: Vec<u64> = core.split('.').map_while(|s| s.parse().ok()).collect();
        if numbers.is_empty() {
            return None;
        }
        Some(Self { raw: token.to_string(), numbers, pre })
    }

    pub fn as_str(&self) -> &str {
        &self.raw
    }

    pub fn is_prerelease(&self) -> bool {
        self.pre.is_some()
    }

    pub fn is_nightly(&self) -> bool {
        self.pre.as_deref().is_some_and(|p| p.starts_with("nightly"))
    }

    fn segment(&self, i: usize) -> u64 {
        self.numbers.get(i).copied().unwrap_or(0)
    }
}

impl Ord for ProductVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        let len = self.numbers.len().max(other.numbers.len());
        for i in 0..len {
            match self.segment(i).cmp(&other.segment(i)) {
                Ordering::Equal => continue,
                o => return o,
            }
        }
        match (&self.pre, &other.pre) {
            (None, None) => Ordering::Equal,
            // A release ranks above its prereleases.
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(a), Some(b)) => compare_pre(a, b),
        }
    }
}

impl PartialOrd for ProductVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_pre(a: &str, b: &str) -> Ordering {
    let mut ai = a.split('.');
    let mut bi = b.split('.');
    loop {
        match (ai.next(), bi.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let o = match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(n), Ok(m)) => n.cmp(&m),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    _ => x.cmp(y),
                };
                if o != Ordering::Equal {
                    return o;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> ProductVersion {
        ProductVersion::parse(s).unwrap()
    }

    #[test]
    fn numeric_not_lexical() {
        assert!(v("0.1.10") > v("0.1.9"));
        assert!(v("v1.0.0") > v("0.99.99"));
    }

    #[test]
    fn release_beats_prerelease_and_nightlies_order_by_date() {
        assert!(v("0.1.59") > v("0.1.59-nightly.20261207"));
        assert!(v("0.1.59-nightly.20261208") > v("0.1.59-nightly.20261207"));
        assert!(v("0.1.59-nightly.20261207") > v("0.1.58"));
        assert!(v("0.1.59-nightly.1").is_nightly());
    }

    #[test]
    fn tolerant_formats() {
        assert_eq!(v("OpenIDEA 0.1.58").as_str(), "0.1.58");
        assert_eq!(v("1.2.3.4"), v("1.2.3.4"));
        assert_eq!(v("1.2").cmp(&v("1.2.0")), Ordering::Equal);
        assert_eq!(v("1.2.3+build5").as_str(), "1.2.3");
        assert!(ProductVersion::parse("unknown").is_none());
    }
}
