/// A glob pattern used to ignore files. Patterns ending with `/` match as a
/// directory prefix; all others are matched via fnmatch-style glob.
pub struct GlobPattern(String);

impl GlobPattern {
    pub fn new(s: impl Into<String>) -> Self {
        GlobPattern(s.into())
    }

    pub fn matches(&self, filename: &str) -> bool {
        if self.0.ends_with('/') {
            filename.starts_with(self.0.as_str())
        } else {
            fnmatch(filename, &self.0)
        }
    }
}

/// Returns true if `filename` matches `pattern` using fnmatch-style glob where
/// `*` matches any character including `/` (Python fnmatch.fnmatch behavior).
pub fn fnmatch(filename: &str, pattern: &str) -> bool {
    glob_match(pattern.as_bytes(), filename.as_bytes())
}

/// Iterative glob matcher using a two-pointer backtracking algorithm.
/// Avoids recursion to prevent stack overflow on pathological inputs.
fn glob_match(pattern: &[u8], string: &[u8]) -> bool {
    let (mut pi, mut si) = (0usize, 0usize);
    let mut star_pi = usize::MAX; // index after the last seen '*' in pattern
    let mut star_si = 0usize; // string index when '*' was recorded

    while si < string.len() {
        if pi < pattern.len() && (pattern[pi] == b'?' || pattern[pi] == string[si]) {
            pi += 1;
            si += 1;
        } else if pi < pattern.len() && pattern[pi] == b'*' {
            // Record '*' position; advance pattern but not string ('*' can match zero chars)
            star_pi = pi + 1;
            star_si = si;
            pi += 1;
        } else if star_pi != usize::MAX {
            // Mismatch — backtrack: '*' consumes one more character
            star_si += 1;
            si = star_si;
            pi = star_pi;
        } else {
            return false;
        }
    }

    // Consume any trailing '*' in pattern
    while pi < pattern.len() && pattern[pi] == b'*' {
        pi += 1;
    }
    pi == pattern.len()
}

/// Returns true if `filename` should be ignored according to the given patterns.
pub fn is_ignored(filename: &str, patterns: &[GlobPattern]) -> bool {
    patterns.iter().any(|p| p.matches(filename))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_exact_match() {
        assert!(fnmatch("package-lock.json", "package-lock.json"));
        assert!(!fnmatch("package.json", "package-lock.json"));
    }

    #[test]
    fn test_star_matches_slash() {
        // * should match across directory separators
        assert!(fnmatch("node_modules/abc/def.py", "node_modules/*"));
    }

    #[test]
    fn test_is_ignored_directory_prefix() {
        let patterns = vec![GlobPattern::new("build/")];
        assert!(is_ignored("build/index.html", &patterns));
        assert!(!is_ignored("src/build/foo.ts", &patterns));
    }

    #[test]
    fn test_is_ignored_glob() {
        let patterns = vec![GlobPattern::new("node_modules/*")];
        assert!(is_ignored("node_modules/abc/def.py", &patterns));
        assert!(!is_ignored("app/root.tsx", &patterns));
    }

    #[test]
    fn test_deep_star_no_stack_overflow() {
        // Pathological pattern that would overflow with a recursive matcher
        let pattern = "*a".repeat(20);
        let string = "b".repeat(200);
        assert!(!fnmatch(&string, &pattern)); // should return false without panicking
    }
}
