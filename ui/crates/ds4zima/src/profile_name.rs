//! Checks for profile names (they become file names in the core).

const BAD: [char; 9] = ['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

pub fn check(name: &str, existing: &[String]) -> Result<(), &'static str> {
    let n = name.trim();
    if n.is_empty() {
        return Err("Enter a name.");
    }
    if n.chars().any(|c| BAD.contains(&c) || c.is_control()) {
        return Err("A name cannot contain \\ / : * ? \" < > |");
    }
    if n.ends_with('.') {
        return Err("A name cannot end with a dot.");
    }
    if existing.iter().any(|e| e.eq_ignore_ascii_case(n)) {
        return Err("A profile with that name exists.");
    }
    Ok(())
}

/// `base`, or `base (2)`, `base (3)` ... that is not taken.
pub fn unique(base: &str, existing: &[String]) -> String {
    let base: String = base.chars().filter(|c| !BAD.contains(c) && !c.is_control()).collect();
    let base = if base.trim().is_empty() { "Imported".to_owned() } else { base.trim().to_owned() };
    if check(&base, existing).is_ok() {
        return base;
    }
    (2..)
        .map(|n| format!("{base} ({n})"))
        .find(|c| check(c, existing).is_ok())
        .unwrap_or(base)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<String> {
        vec!["Default".into(), "Xbox".into()]
    }

    #[test]
    fn rejects_bad_names() {
        assert!(check("", &names()).is_err());
        assert!(check("  ", &names()).is_err());
        assert!(check("a/b", &names()).is_err());
        assert!(check("xbox", &names()).is_err());
        assert!(check("Racing", &names()).is_ok());
    }

    #[test]
    fn makes_unique_names() {
        assert_eq!(unique("Racing", &names()), "Racing");
        assert_eq!(unique("Xbox", &names()), "Xbox (2)");
        assert_eq!(unique("a:b", &names()), "ab");
        assert_eq!(unique("???", &names()), "Imported");
    }
}
