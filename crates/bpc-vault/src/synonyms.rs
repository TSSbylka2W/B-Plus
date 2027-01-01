const GROUPS: [(&[&str], &[&str]); 21] = [
    (
        &["адрес", "address", "addr", "указател", "pointer", "ptr"],
        &[],
    ),
    (&["поток", "thread", "stream", "нить"], &[]),
    (&["длин", "length", "line", "строк", "размер", "size"], &[]),
    (
        &[
            "ошиб",
            "error",
            "err",
            "диагностик",
            "diagnostic",
            "почин",
            "исправ",
            "fix",
            "bug",
            "баг",
        ],
        &["e0"],
    ),
    (&["файл", "file", "path", "пут", "исходник"], &[]),
    (&["структур", "struct"], &[]),
    (&["функци", "function", "method", "метод", "fn"], &[]),
    (
        &[
            "памят",
            "memory",
            "mem",
            "арен",
            "arena",
            "alloc",
            "аллокац",
            "vault",
            "хранилищ",
        ],
        &[],
    ),
    (&["выравн", "align", "alignment", "padding"], &[]),
    (&["границ", "bound", "bounds", "range", "диапазон"], &[]),
    (&["контракт", "contract", "requires", "ensures"], &[]),
    (&["запрет", "forbid", "forbidden", "deny", "ban"], &[]),
    (
        &["тест", "test", "assert", "проверк", "паден", "panic"],
        &[],
    ),
    (
        &[
            "сборк",
            "build",
            "cargo",
            "компиляц",
            "compile",
            "релиз",
            "пересоб",
            "бинарник",
            "release",
            "exe",
        ],
        &[],
    ),
    (&["коммент", "comment"], &[]),
    (
        &[
            "индекс",
            "index",
            "sync",
            "синхрон",
            "обнов",
            "запис",
            "write",
            "vault.idx",
        ],
        &[],
    ),
    (
        &[
            "поиск",
            "искать",
            "search",
            "find",
            "найти",
            "grep",
            "recall",
            "briefing",
            "брифинг",
            "контекст",
            "context",
            "сводк",
        ],
        &[],
    ),
    (&["список", "list", "glob", "files"], &[]),
    (
        &[
            "вызов",
            "caller",
            "callee",
            "calls",
            "ссылки",
            "refs",
            "reference",
        ],
        &[],
    ),
    (&["синтакс", "syntax", "парсер", "parser"], &[]),
    (
        &[
            "архитектур",
            "architecture",
            "architect",
            "подсистем",
            "subsystem",
        ],
        &[],
    ),
];

fn root_matches(token: &str, root: &str) -> bool {
    if token == root {
        return true;
    }
    let root_len = root.chars().count();
    let token_len = token.chars().count();
    if root_len < 3 || token_len < 3 {
        return false;
    }
    token.starts_with(root) || root.starts_with(token)
}

pub fn expand(term: &str) -> (Vec<String>, Vec<String>) {
    let mut terms = Vec::new();
    let mut prefixes = Vec::new();
    for (roots, group_prefixes) in GROUPS {
        if roots.iter().any(|root| root_matches(term, root)) {
            for root in roots {
                if !terms.iter().any(|existing| existing == root) {
                    terms.push((*root).to_owned());
                }
            }
            for prefix in group_prefixes {
                if !prefixes.iter().any(|existing| existing == prefix) {
                    prefixes.push((*prefix).to_owned());
                }
            }
        }
    }
    (terms, prefixes)
}

#[cfg(test)]
mod tests {
    use super::expand;

    #[test]
    fn expands_cross_language_synonyms() {
        let (terms, _prefixes) = expand("поток");
        assert!(terms.iter().any(|term| term == "thread"));
        let (terms, _) = expand("addr");
        assert!(terms.iter().any(|term| term == "адрес"));
        let (terms, prefixes) = expand("ошибк");
        assert!(terms.iter().any(|term| term == "error"));
        assert!(prefixes.iter().any(|prefix| prefix == "e0"));
        let (terms, _) = expand("пересобери");
        assert!(terms.iter().any(|term| term == "cargo"));
        let (terms, _) = expand("релиз");
        assert!(terms.iter().any(|term| term == "release"));
        let (terms, _) = expand("почини");
        assert!(terms.iter().any(|term| term == "fix"));
    }
}
