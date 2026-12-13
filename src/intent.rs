//! Conservative intent routing. Only explicit paths and identifiers can
//! trigger structural operations. No code execution, writes or Git commands.
use crate::{code, find, scope};
use std::{collections::BTreeSet, path::Path};
#[derive(Debug, PartialEq, Eq)]
pub enum Intent {
    Impact(Vec<String>),
    Audit(Option<String>),
    Symbols(Vec<String>),
    Files(Vec<String>),
    MixedSymbols(Vec<String>),
    MixedFiles(Vec<String>),
}

pub fn decompose(request: String) -> Vec<String> {
    if request.chars().count() > 1000 {
        return vec![request];
    }
    let questions: Vec<_> = request
        .split(['?', '？', '؟'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .take(9)
        .collect();
    if (2..=8).contains(&questions.len()) {
        return questions.into_iter().map(str::to_owned).collect();
    }
    // Keep a separately asked contract question when the other clause routes to code.
    if let [question] = questions.as_slice() {
        if !excludes_docs(question) {
            for joiner in [" e ", " and "] {
                for (at, _) in question.match_indices(joiner) {
                    let left = question[..at].trim();
                    let right = question[at + joiner.len()..].trim();
                    if !matches!(
                        find::normalize(right).split_whitespace().next(),
                        Some(
                            "where" | "what" | "how" | "which" | "onde" | "qual" | "quais" | "como"
                        )
                    ) {
                        continue;
                    }
                    let contract = |s: &str| {
                        find::normalize(s)
                            .split_whitespace()
                            .any(|word| matches!(word, "contrato" | "contract"))
                    };
                    let source = |s: &str| {
                        matches!(infer(s), Ok(Some(Intent::Symbols(_) | Intent::Files(_))))
                    };
                    if (contract(left) && source(right)) || (contract(right) && source(left)) {
                        return vec![left.to_owned(), right.to_owned()];
                    }
                }
            }
        }
    }
    vec![request]
}

fn tokens(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '"' | '\'' | '\u{60}' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';'
            )
    })
    .map(|s| s.trim_end_matches(['.', '?', ':', '!']))
    .filter(|s| !s.is_empty())
}
fn path_tokens(text: &str) -> Result<Vec<String>, String> {
    let mut paths = BTreeSet::new();
    for raw in tokens(text) {
        let raw = raw.replace('\\', "/");
        if raw.contains("://") {
            continue;
        }
        let p = Path::new(&raw);
        if !code::supported(p) && !scope::markdown(p) {
            continue;
        }
        let p = scope::relative(p)?;
        if scope::in_archive(&p) {
            return Err("archive paths are not context targets".into());
        }
        paths.insert(scope::display(&p));
        if paths.len() > 8 {
            return Err("at most 8 explicit paths in one request".into());
        }
    }
    Ok(paths.into_iter().collect())
}
fn docs_negated(normalized: &str) -> bool {
    [
        "not documentation",
        "not the documentation",
        "without documentation",
        "not docs",
        "without docs",
        "nao documentacao",
        "nao a documentacao",
        "nao na documentacao",
        "nao pela documentacao",
        "sem documentacao",
        "nao docs",
        "sem docs",
    ]
    .iter()
    .any(|phrase| normalized.contains(phrase))
}
pub fn excludes_docs(text: &str) -> bool {
    docs_negated(&find::normalize(text))
}
fn wants_docs(normalized: &str) -> bool {
    let words: BTreeSet<_> = normalized.split_whitespace().collect();
    [
        "docs",
        "doc",
        "document",
        "documents",
        "documentation",
        "documento",
        "documentos",
        "documentacao",
        "markdown",
    ]
    .iter()
    .any(|w| words.contains(w))
        && !docs_negated(normalized)
}
pub fn needs_source(text: &str) -> bool {
    let normalized = find::normalize(text);
    let words: BTreeSet<_> = normalized.split_whitespace().collect();
    wants_docs(&normalized)
        && [
            "code",
            "codigo",
            "source",
            "fonte",
            "implementation",
            "implementacao",
        ]
        .iter()
        .any(|w| words.contains(w))
}
pub fn implicit_symbols(text: &str) -> Vec<String> {
    let normalized = find::normalize(text);
    if !normalized
        .split_whitespace()
        .any(|w| matches!(w, "default" | "defaults" | "padrao" | "padroes"))
    {
        return Vec::new();
    }
    let mut names = BTreeSet::new();
    for raw in tokens(text) {
        let likely = (raw.chars().any(char::is_lowercase)
            && raw.chars().skip(1).any(char::is_uppercase))
            || raw.contains('_')
            || raw.contains("::");
        if likely
            && raw.chars().count() <= 160
            && raw
                .rsplit(['.', ':'])
                .find(|part| !part.is_empty())
                .is_some_and(|part| part.chars().count() >= 2)
            && raw
                .chars()
                .next()
                .is_some_and(|c| c.is_alphabetic() || c == '_')
            && raw
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | ':' | '$'))
            && !scope::markdown(Path::new(raw))
            && !code::supported(Path::new(raw))
        {
            names.insert(raw.to_owned());
            if names.len() > 8 {
                break;
            }
        }
    }
    names.into_iter().collect()
}
pub fn infer(text: &str) -> Result<Option<Intent>, String> {
    if text.trim().is_empty() || text.chars().count() > 1000 {
        return Err("request must contain 1 to 1000 characters".into());
    }
    let normalized = find::normalize(text);
    let words: BTreeSet<_> = normalized.split_whitespace().collect();
    let has = |terms: &[&str]| terms.iter().any(|s| words.contains(s));
    let docs = wants_docs(&normalized);
    let impact = has(&[
        "impact",
        "impacts",
        "impacto",
        "impactos",
        "affected",
        "afeta",
        "afetado",
        "afetada",
        "afetados",
        "afetadas",
        "rename",
        "renamed",
        "renomear",
        "renomeado",
        "renomeada",
        "renomeacao",
        "refactor",
        "refactoring",
        "refatorar",
        "refatoracao",
        "delete",
        "remove",
        "remover",
        "excluir",
        "dependem",
        "depends",
        "depending",
        "referencing",
        "references",
        "referenciam",
        "referencia",
        "referencias",
        "revisados",
        "revisar",
    ]);
    let audit = has(&[
        "audit",
        "audite",
        "auditar",
        "auditoria",
        "orphans",
        "orphan",
        "orfaos",
        "orfa",
        "orfas",
        "orfao",
    ]) || normalized.contains("broken links")
        || normalized.contains("links quebrados");
    let code_intent = has(&[
        "class",
        "classe",
        "classes",
        "function",
        "functions",
        "funcao",
        "funcoes",
        "method",
        "methods",
        "metodo",
        "metodos",
        "definition",
        "definitions",
        "declaracao",
        "declaracoes",
        "declaration",
        "declarations",
        "symbol",
        "symbols",
        "simbolo",
        "simbolos",
        "defined",
        "implemented",
        "implements",
        "implementado",
        "implementada",
        "implementados",
        "implementadas",
        "implementa",
        "definida",
        "definido",
        "implementation",
        "implementacao",
        "code",
        "codigo",
        "source",
        "fonte",
    ]);
    if !(docs && impact || audit || code_intent) {
        return Ok(None);
    }
    let paths = path_tokens(text)?;
    if docs && impact && !paths.is_empty() {
        return Ok(Some(Intent::Impact(paths)));
    }
    if audit
        && (docs || normalized.contains("broken links") || normalized.contains("links quebrados"))
    {
        let md: Vec<_> = paths
            .into_iter()
            .filter(|p| scope::markdown(Path::new(p)))
            .collect();
        if md.len() > 1 {
            return Err("specify one audit index".into());
        }
        return Ok(Some(Intent::Audit(md.into_iter().next())));
    }
    if code_intent {
        let source: Vec<_> = paths
            .into_iter()
            .filter(|p| code::supported(Path::new(p)))
            .collect();
        let map = has(&[
            "map",
            "mapa",
            "declaracoes",
            "declarations",
            "classes",
            "funcoes",
            "functions",
            "symbols",
            "simbolos",
            "methods",
            "metodos",
        ]);
        if map && !source.is_empty() {
            return Ok(Some(if docs {
                Intent::MixedFiles(source)
            } else {
                Intent::Files(source)
            }));
        }
        let mut names = BTreeSet::new();
        let mut after_marker = false;
        for raw in tokens(text) {
            let lower = find::normalize(raw);
            let marker = matches!(
                lower.as_str(),
                "classe"
                    | "class"
                    | "classes"
                    | "funcao"
                    | "function"
                    | "funcoes"
                    | "functions"
                    | "metodo"
                    | "method"
                    | "metodos"
                    | "methods"
                    | "symbol"
                    | "simbolo"
                    | "symbols"
                    | "simbolos"
                    | "declaration"
                    | "declaracao"
                    | "declarations"
                    | "declaracoes"
                    | "constructor"
                    | "construtor"
            );
            let valid = raw
                .chars()
                .next()
                .is_some_and(|c| c.is_alphabetic() || c == '_')
                && raw
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | ':'))
                && raw.chars().count() >= 2
                && raw.chars().count() <= 160;
            let likely = (raw.chars().any(char::is_lowercase)
                && raw.chars().skip(1).any(char::is_uppercase))
                || raw.contains('_')
                || raw.contains("::")
                || (!docs
                    && raw.chars().any(char::is_alphabetic)
                    && !raw.chars().any(char::is_lowercase));
            let mut name_found = false;
            if valid
                && !marker
                && !scope::markdown(Path::new(raw))
                && !code::supported(Path::new(raw))
                && (likely || (after_marker && raw.chars().next().is_some_and(char::is_uppercase)))
            {
                names.insert(raw.to_owned());
                name_found = true;
            }
            after_marker = marker
                || (after_marker
                    && (name_found || matches!(lower.as_str(), "and" | "e" | "or" | "ou")));
            if names.len() > 8 {
                return Err("at most 8 source identifiers".into());
            }
        }
        if !names.is_empty() {
            let names = names.into_iter().collect();
            return Ok(Some(if docs {
                Intent::MixedSymbols(names)
            } else {
                Intent::Symbols(names)
            }));
        }
        if !source.is_empty() {
            return Ok(Some(if docs {
                Intent::MixedFiles(source)
            } else {
                Intent::Files(source)
            }));
        }
    }
    Ok(None)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn routes_only_grounded_intents() {
        assert_eq!(
            infer("Quais documentos sao afetados se eu renomear src/Auth.cs?").unwrap(),
            Some(Intent::Impact(vec!["src/Auth.cs".into()]))
        );
        assert_eq!(
            infer("documents referencing src/Auth.cs explicitly").unwrap(),
            Some(Intent::Impact(vec!["src/Auth.cs".into()]))
        );
        assert_eq!(
            infer("Audite os links quebrados da documentacao.").unwrap(),
            Some(Intent::Audit(None))
        );
        assert_eq!(
            infer("Onde esta definida a classe AuthService?").unwrap(),
            Some(Intent::Symbols(vec!["AuthService".into()]))
        );
        assert_eq!(
            infer("Liste classes e metodos de src/Auth.cs").unwrap(),
            Some(Intent::Files(vec!["src/Auth.cs".into()]))
        );
        assert_eq!(
            infer(
                "Compare session TTL na documentação com a implementação da classe SessionPolicy"
            )
            .unwrap(),
            Some(Intent::MixedSymbols(vec!["SessionPolicy".into()]))
        );
        assert_eq!(
            infer("Locate declarations for STOP and NOISE").unwrap(),
            Some(Intent::Symbols(vec!["NOISE".into(), "STOP".into()]))
        );
        assert_eq!(
            infer("Compare documentation and source for symbols STOP and NOISE").unwrap(),
            Some(Intent::MixedSymbols(vec!["NOISE".into(), "STOP".into()]))
        );
        assert_eq!(
            infer("Compare documentation about session and source src/Services/AuthService.cs")
                .unwrap(),
            Some(Intent::MixedFiles(vec![
                "src/Services/AuthService.cs".into()
            ]))
        );
        assert_eq!(
            infer("Locate the class AuthService in code, not documentation").unwrap(),
            Some(Intent::Symbols(vec!["AuthService".into()]))
        );
        assert!(infer("Quais documentos sao afetados por ../outside.cs?").is_err());
        assert_eq!(infer("contrato de sessao").unwrap(), None);
        assert_eq!(
            implicit_symbols("TicketRetryLimit valor padrão efetivo"),
            ["TicketRetryLimit"]
        );
        assert!(implicit_symbols("session TTL").is_empty());
        assert!(implicit_symbols("configuração padrão _").is_empty());
    }
}
