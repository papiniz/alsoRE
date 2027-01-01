use std::collections::HashMap;

pub fn squeeze(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.starts_with(['{', '[']) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
            return value.to_string();
        }
    }
    let mut out = String::with_capacity(trimmed.len());
    let mut lines = trimmed.lines().map(str::trim_end).peekable();
    let mut blank = false;
    while let Some(line) = lines.next() {
        if line.is_empty() {
            if !blank {
                out.push('\n');
            }
            blank = true;
            continue;
        }
        blank = false;
        let mut count = 1;
        while lines.peek() == Some(&line) {
            lines.next();
            count += 1;
        }
        if count >= 3 {
            out.push_str(&format!("{line}  [x{count}]\n"));
        } else {
            for _ in 0..count {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    out.trim_end().to_string()
}

pub fn paginate(text: &str, max: usize) -> Vec<String> {
    let max = max.max(256);
    let mut pages = Vec::new();
    let mut rest = text;
    while rest.len() > max {
        let mut end = max;
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        if let Some(newline) = rest[..end].rfind('\n') {
            if newline > max / 2 {
                end = newline + 1;
            }
        }
        pages.push(rest[..end].to_string());
        rest = &rest[end..];
    }
    pages.push(rest.to_string());
    pages
}

#[derive(Default)]
pub struct Pages {
    next: u32,
    stored: HashMap<u32, Vec<String>>,
}

impl Pages {
    pub fn first(&mut self, text: &str, max: usize) -> String {
        let pages = paginate(text, max);
        if pages.len() == 1 {
            return text.to_string();
        }
        self.next += 1;
        let handle = self.next;
        let first = format!(
            "{}\n[page 1 of {}. Call re_more with handle {handle} and page 2 only if you need more.]",
            pages[0],
            pages.len()
        );
        self.stored.insert(handle, pages);
        if handle > 64 {
            self.stored.remove(&(handle - 64));
        }
        first
    }

    pub fn page(&self, handle: u32, page: usize) -> Option<String> {
        let pages = self.stored.get(&handle)?;
        let text = pages.get(page.checked_sub(1)?)?;
        Some(format!("{text}\n[page {page} of {}]", pages.len()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squeezes_repeats_and_json() {
        assert_eq!(squeeze("nop  \nnop\nnop\n\n\n\nret"), "nop  [x3]\n\nret");
        assert_eq!(squeeze("a\na"), "a\na");
        assert_eq!(squeeze("{\n  \"a\": 1\n}"), "{\"a\":1}");
        assert_eq!(squeeze("{not json"), "{not json");
    }

    #[test]
    fn pages_lose_nothing_and_respect_characters() {
        let text: String = (0..400).map(|i| format!("satır {i} ğüş\n")).collect();
        let pages = paginate(&text, 500);
        assert!(pages.len() > 3 && pages.iter().all(|p| p.len() <= 500));
        assert_eq!(pages.concat(), text);
        let mut store = Pages::default();
        assert!(store.first(&text, 500).contains("handle 1"));
        assert!(store.page(1, 2).unwrap().contains("page 2 of"));
        assert!(store.page(1, 0).is_none() && store.page(9, 1).is_none());
    }
}
