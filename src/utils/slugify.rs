const FALLBACK_SLUG: &str = "artifact";

pub fn slugify(input: &str) -> String {
    let mut out = String::new();
    let mut needs_dash = false;

    for ch in input.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            if needs_dash && !out.is_empty() {
                out.push('-');
            }
            needs_dash = false;
            out.push(lower);
        } else if !out.is_empty() {
            needs_dash = true;
        }
    }

    if out.is_empty() {
        FALLBACK_SLUG.to_string()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::slugify;

    #[test]
    fn collapses_delimiters() {
        assert_eq!(slugify("Trace Decision Path"), "trace-decision-path");
        assert_eq!(slugify("trace---decision___path"), "trace-decision-path");
    }

    #[test]
    fn strips_non_ascii() {
        assert_eq!(
            slugify("Map bgpd module structure!"),
            "map-bgpd-module-structure"
        );
        assert_eq!(slugify("中文测试"), "artifact");
    }

    #[test]
    fn trims_hyphens() {
        assert_eq!(slugify("  leading and trailing  "), "leading-and-trailing");
    }

    #[test]
    fn fallback_when_empty() {
        assert_eq!(slugify(""), "artifact");
        assert_eq!(slugify("!!!"), "artifact");
    }
}
