use serde_json::Value;
use std::{ffi::OsStr, fs, path::Path, process::Command};

fn run(root: &Path, args: &[&str]) -> Value {
    run_with(OsStr::new(env!("CARGO_BIN_EXE_docatlas")), root, args)
}

fn run_with(binary: &OsStr, root: &Path, args: &[&str]) -> Value {
    let output = Command::new(binary)
        .args(args)
        .arg("--root")
        .arg(root)
        .env("DOCATLAS_METRICS", "0")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn report_comparison(root: &Path, cases: &[(&str, &str)], cohort: &str) {
    let Some(baseline) = std::env::var_os("DOCATLAS_TEST_RETRIEVAL_BASELINE") else {
        return;
    };
    let mut args = vec!["find", "--indexed", "--limit", "1"];
    for (query, _) in cases {
        args.extend(["--query", *query]);
    }
    for (label, binary) in [
        ("baseline", baseline.as_os_str()),
        ("candidate", OsStr::new(env!("CARGO_BIN_EXE_docatlas"))),
    ] {
        let report = run_with(binary, root, &args);
        let groups = report["groups"].as_array().unwrap();
        assert_eq!(groups.len(), cases.len());
        let mut correct = 0;
        let mut partial = 0;
        let mut absent = 0;
        for (group, (_, expected)) in groups.iter().zip(cases) {
            let hit = &group["hits"][0];
            correct += usize::from(
                hit["text"]
                    .as_str()
                    .is_some_and(|text| text.contains(expected)),
            );
            partial += usize::from(
                hit["match_note"]
                    .as_str()
                    .is_some_and(|note| note.starts_with("partial")),
            );
            absent += usize::from(hit.is_null());
        }
        println!(
            "{cohort} {label}: {correct}/{} correct, {partial} partial, {absent} absent",
            cases.len()
        );
    }
}

#[test]
fn localized_catalog_and_unicode_evidence() {
    let project = tempfile::tempdir().unwrap();
    let docs = project.path().join("docs");
    fs::create_dir(&docs).unwrap();
    fs::write(docs.join("README.md"), "---\ndocumentation_schema: 2\n---\n\n# 文書\n\n<!-- doc-atlas:index -->\n| 話題 | 用途 | リンク |\n| --- | --- | --- |\n| 認証 | 契約 | [契約](認証.md) |\n| 会话 | 合同 | [合同](会话.md) |\n| اختبار | دليل | [دليل](دليل.md) |\n<!-- /doc-atlas:index -->\n").unwrap();
    fs::write(
        docs.join("認証.md"),
        "# ログイン\n\nこの認証設定を変更します。 JP-731\n",
    )
    .unwrap();
    fs::write(
        docs.join("会话.md"),
        "# 访客\n\n修改会话超时的步骤。 CN-415\n",
    )
    .unwrap();
    fs::write(
        docs.join("دليل.md"),
        "# دليل\n\nالتَّحَقُّقُ الآمن مطلوب. AR-818\n",
    )
    .unwrap();

    assert_eq!(run(project.path(), &["validate", "--force"])["ok"], true);
    let cases = [
        ("認証設定", "docs/認証.md", "JP-731"),
        ("会话超时", "docs/会话.md", "CN-415"),
        ("التَّحَقُّقُ الا\u{0653}من", "docs/دليل.md", "AR-818"),
    ];
    for (query, path, marker) in cases {
        for mode in [&["find", "--indexed"][..], &["find"][..]] {
            let mut args = mode.to_vec();
            args.extend(["--query", query]);
            let report = run(project.path(), &args);
            let hit = &report["groups"][0]["hits"][0];
            assert_eq!(hit["path"], path, "{mode:?}: {report}");
            assert!(hit["text"].as_str().unwrap().contains(marker));
        }
    }
    let mixed = run(
        project.path(),
        &["context", "--request", "認証設定？会话超时？"],
    );
    let text = mixed["text"].as_str().unwrap();
    assert!(text.contains("JP-731") && text.contains("CN-415"), "{text}");
    report_comparison(
        project.path(),
        &cases.map(|(query, _, marker)| (query, marker)),
        "Japanese, Chinese and Arabic",
    );
}

#[test]
fn ranking_preserves_original_spelling_and_reports_coverage() {
    let project = tempfile::tempdir().unwrap();
    fs::create_dir(project.path().join("docs")).unwrap();
    for (path, text) in [
        ("pt.md", "# Sessão\nAutenticação de usuários PT-731\n"),
        ("en.md", "# Identity Provider Configuration\nUsers authenticate through a separate provider. EN-512\n"),
        ("es.md", "# Registro\nAño fiscal ES-713\n"),
        ("distractor.md", "# Registro\nAno fiscal DECOY\n"),
        ("fr.md", "# Rapport\nRéglage des délais FR-491\n"),
        ("de.md", "# Zugriff\nSicherer Zugriff DE-439\n"),
        ("cache.md", "# Cache\nCache invalidation CACHE-875\n"),
        ("a.md", "# Queue\nQueue policy TIE-100\n"),
        ("b.md", "# Queue\nQueue policy TIE-101\n"),
    ] {
        fs::write(project.path().join("docs").join(path), text).unwrap();
    }
    let cases = [
        ("Autenticação de usuários", "PT-731"),
        ("users authenticate", "EN-512"),
        ("Año fiscal", "ES-713"),
        ("re\u{301}glage des de\u{301}lais", "FR-491"),
        ("sicherer zugriff", "DE-439"),
    ];
    for (query, expected) in cases {
        for mode in [&["find", "--indexed"][..], &["find"][..]] {
            let mut args = mode.to_vec();
            args.extend(["--query", query, "--limit", "1"]);
            let result = run(project.path(), &args);
            let group = &result["groups"][0];
            assert_eq!(group["match_status"], "complete", "{mode:?}: {result}");
            assert!(
                group["hits"][0]["text"]
                    .as_str()
                    .unwrap()
                    .contains(expected),
                "{mode:?}: {result}"
            );
        }
    }
    report_comparison(project.path(), &cases, "Latin scripts");
    let result = run(
        project.path(),
        &[
            "find",
            "--indexed",
            "--query",
            "cache invalidation impossibleterm",
            "--query",
            "nowhereword",
            "--query",
            "queue policy",
        ],
    );
    assert_eq!(result["groups"][0]["match_status"], "partial", "{result}");
    assert!(result["groups"][0]["hits"][0]["match_note"]
        .as_str()
        .unwrap()
        .contains("impossibleterm"));
    assert_eq!(result["groups"][1]["match_status"], "absent");
    assert_eq!(result["groups"][2]["match_status"], "ambiguous", "{result}");
}

#[test]
fn spelling_symbols_and_all_query_terms_remain_evidence_requirements() {
    let project = tempfile::tempdir().unwrap();
    fs::create_dir(project.path().join("docs")).unwrap();
    for (path, text) in [
        ("year.md", "# Registro\nAno fiscal OTHER-MEANING\n"),
        ("plain.md", "# Menu\nCote COTE-PLAIN\n"),
        ("sharp.md", "# Language\nC# compiler SHARP-731\n"),
        ("plus.md", "# Language\nC++ compiler PLUS-731\n"),
        (
            "identity.md",
            "# Identity\nAUTH_731 credentials UNDERSCORE-731\n",
        ),
        ("canonical.md", "# Cafe\nCafé résumé EXACT-491\n"),
    ] {
        fs::write(project.path().join("docs").join(path), text).unwrap();
    }
    for mode in [&["find", "--indexed"][..], &["find"][..]] {
        for query in ["Año fiscal", "Côté", "AUTH-731 credentials"] {
            let mut args = mode.to_vec();
            args.extend(["--query", query, "--limit", "1"]);
            let result = run(project.path(), &args);
            assert_ne!(
                result["groups"][0]["match_status"], "complete",
                "different spelling or identifier cannot be complete evidence: {mode:?}: {result}"
            );
        }
        for (query, expected) in [
            ("C# compiler", "SHARP-731"),
            ("C++ compiler", "PLUS-731"),
            ("Cafe\u{301} re\u{301}sume\u{301}", "EXACT-491"),
        ] {
            let mut args = mode.to_vec();
            args.extend(["--query", query, "--limit", "1"]);
            let result = run(project.path(), &args);
            let group = &result["groups"][0];
            assert_eq!(group["match_status"], "complete", "{mode:?}: {result}");
            assert!(
                group["hits"][0]["text"]
                    .as_str()
                    .unwrap()
                    .contains(expected),
                "{result}"
            );
        }
    }

    let terms: Vec<_> = (0..32).map(|i| format!("term{i:02}")).collect();
    fs::write(
        project.path().join("docs/long.md"),
        format!("# Long query\n{}\n", terms.join(" ")),
    )
    .unwrap();
    let query = format!("{} missingtail", terms.join(" "));
    let result = run(
        project.path(),
        &["find", "--indexed", "--query", &query, "--limit", "1"],
    );
    assert_eq!(result["groups"][0]["match_status"], "partial", "{result}");
    assert!(result["groups"][0]["hits"][0]["match_note"]
        .as_str()
        .unwrap()
        .contains("missingtail"));
}

#[test]
fn assessed_multilingual_suite_reports_precision_coverage_and_failures() {
    let project = tempfile::tempdir().unwrap();
    fs::create_dir(project.path().join("docs")).unwrap();
    for (path, text) in [
        ("sessão.md", "# Sessão\nAutenticação de usuários. PT-731\nRevogação emergencial de credenciais. PT-732\n"),
        ("identity.md", "# Identity\nUsers authenticate through a separate provider. EN-512\nSession timeout defaults to ten minutes. EN-513\n"),
        ("año.md", "# Registro\nAño fiscal vigente. ES-713\nConfiguración segura del usuario. ES-714\n"),
        ("réglage.md", "# Rapport\nRéglage des délais. FR-491\nRéinitialisation sécurisée. FR-492\n"),
        ("zugriff.md", "# Zugriff\nSicherer Zugriff. DE-439\nÜberprüfung der Anmeldedaten. DE-440\n"),
        ("認証.md", "# ログイン\nこの認証設定を変更します。 JP-731\n資格情報の安全な確認。 JP-732\n"),
        ("会话.md", "# 访客\n修改会话超时的步骤。 CN-415\n密码验证方法。 CN-416\n"),
        ("دليل.md", "# دليل\nالتَّحَقُّقُ الآمن مطلوب. AR-818\nمدة الجلسة عشر دقائق. AR-819\n"),
        ("cote.md", "# Menu\nCote PLAIN-ONLY\n"),
        ("sharp.md", "# Language\nC# compiler SHARP-731\n"),
        ("plus.md", "# Language\nC++ compiler PLUS-731\n"),
        ("cache.md", "# Cache\nCache invalidation CACHE-875\n"),
    ] {
        fs::write(project.path().join("docs").join(path), text).unwrap();
    }
    // Each marker is an assessed answer in its original source excerpt.
    // Wrong markers and unsupported answers are failures, even if labeled complete.
    let cases = [
        ("Autenticação de usuários", "PT-731"),
        ("revogacao emergencial de credenciais", "PT-732"),
        ("autenticac\u{327}a\u{303}o usua\u{301}rios", "PT-731"),
        ("users authenticate", "EN-512"),
        ("session timeout", "EN-513"),
        ("separate provider EN-512", "EN-512"),
        ("Año fiscal", "ES-713"),
        ("Configuración segura", "ES-714"),
        ("An\u{303}o fiscal vigente", "ES-713"),
        ("Réglage des délais", "FR-491"),
        ("Réinitialisation sécurisée", "FR-492"),
        ("re\u{301}glage des de\u{301}lais", "FR-491"),
        ("Sicherer Zugriff", "DE-439"),
        ("Überprüfung der Anmeldedaten", "DE-440"),
        ("u\u{308}berpru\u{308}fung", "DE-440"),
        ("認証設定", "JP-731"),
        ("資格情報", "JP-732"),
        ("認証設定 JP-731", "JP-731"),
        ("会话超时", "CN-415"),
        ("密码验证", "CN-416"),
        ("会话超时 CN-415", "CN-415"),
        ("التَّحَقُّقُ الآمن", "AR-818"),
        ("مدة الجلسة", "AR-819"),
        ("التَّحَقُّقُ الا\u{0653}من", "AR-818"),
        ("C# compiler", "SHARP-731"),
        ("C++ compiler", "PLUS-731"),
    ];
    let negatives = ["Côté", "añó", "認認設定", "absentword731"];

    let assess = |binary: &OsStr, label: &str| {
        let mut correct = 0usize;
        let mut returned = 0usize;
        let mut partial = 0usize;
        let mut wrong = 0usize;
        let mut unsupported = 0usize;
        let mut absent = 0usize;
        let mut known = Vec::new();
        for batch in cases.chunks(8) {
            let mut args = vec!["find", "--indexed", "--limit", "1"];
            for (query, _) in batch {
                args.extend(["--query", query]);
            }
            let result = run_with(binary, project.path(), &args);
            for (group, (_, expected)) in result["groups"].as_array().unwrap().iter().zip(batch) {
                let hit = &group["hits"][0];
                let found = hit["text"]
                    .as_str()
                    .is_some_and(|text| text.contains(expected));
                let is_partial = group["match_status"] == "partial"
                    || hit["match_note"]
                        .as_str()
                        .is_some_and(|note| note.starts_with("partial"));
                let exists = !hit.is_null();
                correct += usize::from(found);
                returned += usize::from(exists);
                partial += usize::from(is_partial);
                wrong += usize::from(exists && !found);
                absent += usize::from(!exists);
                known.push(found);
            }
        }
        for query in negatives {
            let result = run_with(
                binary,
                project.path(),
                &["find", "--indexed", "--limit", "1", "--query", query],
            );
            let hit = &result["groups"][0]["hits"][0];
            returned += usize::from(!hit.is_null());
            unsupported += usize::from(!hit.is_null());
        }
        let precision = if returned == 0 {
            0.0
        } else {
            correct as f64 / returned as f64
        };
        let coverage = correct as f64 / cases.len() as f64;
        let partial_rate = partial as f64 / cases.len() as f64;
        println!(
            "{}",
            serde_json::json!({
                "suite": "multilingual-evidence-v1", "variant": label,
                "answerable": cases.len(), "negative": negatives.len(), "correct": correct,
                "wrong": wrong, "unsupported": unsupported, "absent": absent, "partial": partial,
                "precision": precision, "coverage": coverage, "partial_rate": partial_rate
            })
        );
        (correct, wrong + unsupported + absent, partial_rate, known)
    };
    let baseline = std::env::var_os("DOCATLAS_TEST_RETRIEVAL_BASELINE")
        .map(|binary| assess(&binary, "baseline"));
    let (correct, failures, partial_rate, known) =
        assess(OsStr::new(env!("CARGO_BIN_EXE_docatlas")), "candidate");
    assert_eq!(
        correct,
        cases.len(),
        "every assessed answer must be present"
    );
    assert_eq!(
        failures, 0,
        "incorrect and unsupported answers are failures"
    );
    assert!(partial_rate < 0.25, "partial_rate={partial_rate}");
    if let Some((_, _, _, previous)) = baseline {
        assert!(
            previous
                .iter()
                .zip(&known)
                .all(|(before, after)| !before || *after),
            "previously correct cases must stay correct"
        );
    }
}

#[test]
fn brief_output_exposes_all_evidence_states() {
    let project = tempfile::tempdir().unwrap();
    fs::create_dir(project.path().join("docs")).unwrap();
    for (name, text) in [
        ("cache.md", "# Cache\nCache invalidation CACHE-731\n"),
        ("a.md", "# Queue\nQueue policy TIE-100\n"),
        ("b.md", "# Queue\nQueue policy TIE-101\n"),
    ] {
        fs::write(project.path().join("docs").join(name), text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_docatlas"))
        .args([
            "find",
            "--indexed",
            "--brief",
            "--limit",
            "1",
            "--query",
            "cache invalidation",
            "--query",
            "cache invalidation missingterm",
            "--query",
            "queue policy",
            "--query",
            "nowhereword",
        ])
        .arg("--root")
        .arg(project.path())
        .env("DOCATLAS_METRICS", "0")
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    for status in ["complete", "partial", "ambiguous", "absent"] {
        assert!(text.contains(&format!("[match: {status}]")), "{text}");
    }
    assert!(text.contains("missingterm"), "{text}");
    assert!(!text.contains("confidence"), "{text}");
}

#[test]
fn heading_selection_preserves_meaningful_marks() {
    let project = tempfile::tempdir().unwrap();
    fs::create_dir(project.path().join("docs")).unwrap();
    fs::write(
        project.path().join("docs/accents.md"),
        "# Accents\n\n## Cote\n\nPLAIN-731\n\n## Côté\n\nACCENT-491\n",
    )
    .unwrap();
    for (heading, expected, rejected) in [
        ("COTE", "PLAIN-731", "ACCENT-491"),
        ("co\u{302}te\u{301}", "ACCENT-491", "PLAIN-731"),
    ] {
        let report = run(
            project.path(),
            &["section", "--file", "docs/accents.md", "--heading", heading],
        );
        let text = report["text"].as_str().unwrap();
        assert!(
            text.contains(expected) && !text.contains(rejected),
            "{report}"
        );
    }
    let output = Command::new(env!("CARGO_BIN_EXE_docatlas"))
        .args(["section", "--file", "docs/accents.md", "--heading", "Côte"])
        .arg("--root")
        .arg(project.path())
        .env("DOCATLAS_METRICS", "0")
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(2),
        "a different accent is not evidence"
    );
}

#[test]
fn unaccented_technical_portuguese_preserves_evidence() {
    let project = tempfile::tempdir().unwrap();
    let docs = project.path().join("docs");
    fs::create_dir(&docs).unwrap();
    fs::write(
        docs.join("graphics.md"),
        "# Geometry\nRevis\u{e3}o da malha ap\u{f3}s renderiza\u{e7}\u{e3}o. MESH-742\n",
    )
    .unwrap();
    fs::write(
        docs.join("year.md"),
        "# Calendar\nAno fiscal OTHER-MEANING\n",
    )
    .unwrap();

    for mode in [&["find", "--indexed"][..], &["find"][..]] {
        let mut args = mode.to_vec();
        args.extend(["--query", "revisao apos renderizacao", "--limit", "1"]);
        let result = run(project.path(), &args);
        let group = &result["groups"][0];
        assert_eq!(group["match_status"], "complete", "{mode:?}: {result}");
        assert!(group["hits"][0]["text"]
            .as_str()
            .unwrap()
            .contains("MESH-742"));
        let mut args = mode.to_vec();
        args.extend(["--query", "A\u{f1}o fiscal", "--limit", "1"]);
        let result = run(project.path(), &args);
        assert_ne!(result["groups"][0]["match_status"], "complete");
    }
    let result = run(
        project.path(),
        &["context", "--query", "revisao apos renderizacao"],
    );
    assert!(
        result["text"].as_str().unwrap().contains("MESH-742"),
        "{result}"
    );
}
