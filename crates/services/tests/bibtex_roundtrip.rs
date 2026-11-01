use database::Database;
use models::BibtexEditor;
use parser::BibTeXParser;
use parser::export::{BibTeXExporter, Exporter};
use services::library::LiteratureService;
use std::{collections::BTreeMap, fs, process::Command, sync::Arc};

#[test]
fn imported_types_remain_compatible_with_ieee_and_elsevier_exports() {
    use parser::export::{ElsevierExporter, IeeeExporter};
    let entries = BibTeXParser::parse(r#"
        @inproceedings{paper, title={Example paper}, author={Doe, Jane}, booktitle={Proceedings of the 42nd Test Conference}, year={2025}, pages={1--9}}
        @article{article, title={Example article}, author={Smith, John}, journal={Example Journal}, year={2024}, volume={3}, number={2}}
    "#).unwrap();
    for exporter in [
        &IeeeExporter as &dyn Exporter,
        &ElsevierExporter as &dyn Exporter,
    ] {
        let output = exporter.export_to_string(&entries, false).unwrap();
        assert!(
            output.contains("Proceedings of the Test Conference"),
            "{output}"
        );
        assert!(output.contains("Example Journal"), "{output}");
        assert!(
            output.contains("2025") && output.contains("2024"),
            "{output}"
        );
        assert!(
            output.contains("Doe") && output.contains("Smith"),
            "{output}"
        );
    }
}

const INPUT: &str = r#"
@article{article, author={{Association for Computing Machinery} and Doe, Jane}, title={Article}, journal={Journal}, year={2025}, volume={4}, number={2}, pages={1--9}, month=jan, note={Article note}}
@book{book, editor={{Research and Development} and Smith, John Paul}, title={Book}, publisher={Publisher}, year={2025}, volume={3}, number={2}, series={Series}, address={London}, edition={2}, month=feb, note={Book note}, X-Custom={A value}}
@booklet{booklet, title={Booklet}, author={Doe, Jane}, howpublished={Online}, address={London}, month=mar, year={2024}, note={Booklet note}}
@inbook{inbook, author={Doe, Jane}, title={Book}, chapter={1}, pages={3--5}, publisher={Publisher}, year={2025}, volume={2}, number={1}, series={Series}, type={Part}, address={London}, edition={2}, month=apr, note={Inbook note}}
@incollection{incollection, author={Doe, Jane}, title={Chapter}, booktitle={Collection}, publisher={Publisher}, year={2025}, editor={Smith, John}, volume={2}, number={1}, series={Series}, type={Part}, chapter={3}, pages={5--9}, address={London}, edition={2}, month=may, note={Collection note}}
@inproceedings{inproceedings, author={Doe, Jane}, title={Paper}, booktitle={Proceedings of the 42nd Test Conference}, year={2025}, editor={Smith, John}, volume={2}, number={1}, series={Series}, pages={11--19}, address={London}, month=aug, organization={Society}, publisher={Publisher}, note={Paper note}}
@manual{manual, title={Manual}, author={Doe, Jane}, organization={Society}, address={London}, edition={2}, month=jun, year={2025}, note={Manual note}}
@mastersthesis{mastersthesis, author={Doe, Jane}, title={Masters Thesis}, school={School}, year={2025}, type={Master}, address={London}, month=jul, note={Masters note}}
@phdthesis{phdthesis, author={Doe, Jane}, title={Doctoral Thesis}, school={School}, year={2025}, type={Doctoral}, address={London}, month=sep, note={Doctoral note}}
@proceedings{proceedings, title={Proceedings}, year={2025}, editor={Smith, John}, volume={2}, number={1}, series={Series}, address={London}, month=oct, organization={Society}, publisher={Publisher}, note={Proceedings note}}
@techreport{techreport, author={Doe, Jane}, title={Report}, institution={Institute}, year={2025}, type={Technical}, number={7}, address={London}, month=nov, note={Report note}}
@unpublished{unpublished, author={Doe, Jane}, title={Manuscript}, note={Unpublished}, month=dec, year={2025}}
@misc{misc, title={Preprint}, year={2025}, note={Report; arXiv: 2012.08565}, doi={10.48550/arXiv.2012.08565}, url={https://arxiv.org/abs/2012.08565}}
@customType{custom, title={Custom}, customField={Other value}}
"#;

#[test]
fn bibtex_round_trip_through_reopened_database() {
    let root =
        std::env::temp_dir().join(format!("lumen-bibtex-roundtrip-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&root).unwrap();
    let path = root.join("library.sqlite");
    let items = BibTeXParser::parse(INPUT).unwrap();
    assert_eq!(items.len(), 14);
    let expected: BTreeMap<_, _> = items
        .iter()
        .map(|item| {
            let data = item.bibtex_data.as_ref().unwrap();
            (item.id.clone(), data.clone())
        })
        .collect();
    {
        let db = Arc::new(Database::new(&path).unwrap());
        let service = LiteratureService::new();
        for item in items {
            service
                .save_literature(db.clone(), Arc::new(|| {}), item)
                .unwrap();
        }
    }
    let db = Database::new(&path).unwrap();
    let mut saved = db.get_all_literatures().unwrap();
    assert_eq!(saved.len(), expected.len());
    for item in &saved {
        assert_eq!(item.bibtex_data.as_ref(), Some(&expected[&item.id]));
    }
    let find = |key: &str| {
        saved
            .iter()
            .find(|item| {
                item.bibtex_data
                    .as_ref()
                    .unwrap()
                    .source
                    .as_ref()
                    .unwrap()
                    .citation_key
                    .as_deref()
                    == Some(key)
            })
            .unwrap()
    };
    let conference = find("inproceedings");
    assert_eq!(find("article").authors.len(), 2);
    assert_eq!(
        find("article").authors[0].last_name,
        "Association for Computing Machinery"
    );
    assert!(find("article").authors[0].first_name.is_empty());
    assert_eq!(
        conference
            .bibtex_data
            .as_ref()
            .unwrap()
            .source
            .as_ref()
            .unwrap()
            .original_booktitle
            .as_deref(),
        Some("Proceedings of the 42nd Test Conference")
    );
    assert_eq!(conference.month, Some(8));
    assert!(matches!(
        &find("book").bibtex_data.as_ref().unwrap().editors[0],
        BibtexEditor::Organization { .. }
    ));
    assert_eq!(
        find("misc").doi.as_deref(),
        Some("10.48550/arXiv.2012.08565")
    );
    assert_eq!(
        find("misc").url.as_deref(),
        Some("https://arxiv.org/abs/2012.08565")
    );

    saved.sort_by(|a, b| a.id.cmp(&b.id));
    let unknown = saved.iter().find(|item| item.title == "Custom").unwrap();
    assert!(
        BibTeXExporter
            .export_to_string(std::slice::from_ref(unknown), false)
            .is_err()
    );
    assert_eq!(
        unknown.bibtex_data.as_ref().unwrap().unknown_fields["customField"].value,
        "Other value"
    );
    saved.retain(|item| {
        item.publication.as_ref().is_some_and(|publication| {
            publication.publication_type != models::PublicationType::Unknown
        })
    });
    let output = BibTeXExporter.export_to_string(&saved, false).unwrap();
    let reparsed = BibTeXParser::parse(&output).unwrap();
    assert_eq!(reparsed.len(), 13);
    let mut types = reparsed
        .iter()
        .map(|item| {
            item.bibtex_data
                .as_ref()
                .unwrap()
                .entry_type
                .clone()
                .unwrap()
        })
        .collect::<Vec<_>>();
    types.sort();
    let mut expected_types = saved
        .iter()
        .map(|item| {
            item.bibtex_data
                .as_ref()
                .unwrap()
                .entry_type
                .clone()
                .unwrap()
        })
        .collect::<Vec<_>>();
    expected_types.sort();
    assert_eq!(types, expected_types);
    for original in &saved {
        let original_data = original.bibtex_data.as_ref().unwrap();
        let restored = reparsed
            .iter()
            .find(|candidate| {
                candidate.title == original.title
                    && candidate.bibtex_data.as_ref().unwrap().entry_type
                        == original_data.entry_type
            })
            .expect("exported entry must retain its title and type");
        let restored_data = restored.bibtex_data.as_ref().unwrap();
        assert_eq!(restored.year, original.year, "{}", original.title);
        assert_eq!(restored.month, original.month, "{}", original.title);
        assert_eq!(restored.day, original.day, "{}", original.title);
        assert_eq!(restored.volume, original.volume, "{}", original.title);
        assert_eq!(restored.issue, original.issue, "{}", original.title);
        assert_eq!(restored.pages, original.pages, "{}", original.title);
        assert_eq!(restored.doi, original.doi, "{}", original.title);
        assert_eq!(restored.url, original.url, "{}", original.title);
        assert_eq!(restored.arxiv_id, original.arxiv_id, "{}", original.title);
        assert_eq!(
            restored
                .publication
                .as_ref()
                .map(|value| (&value.name, &value.publication_type)),
            original
                .publication
                .as_ref()
                .map(|value| (&value.name, &value.publication_type)),
            "{}",
            original.title
        );
        let names = |item: &models::Literature| {
            item.authors
                .iter()
                .map(|author| {
                    (
                        author.first_name.clone(),
                        author.middle_name.clone(),
                        author.last_name.clone(),
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(names(restored), names(original), "{}", original.title);
        assert_eq!(
            restored_data.fields, original_data.fields,
            "{}",
            original.title
        );
        assert_eq!(
            restored_data.unknown_fields, original_data.unknown_fields,
            "{}",
            original.title
        );
        assert_eq!(
            restored_data.editors, original_data.editors,
            "{}",
            original.title
        );
    }
    assert!(output.contains("booktitle = {Proceedings of the Test Conference}"));
    assert!(output.contains("arXiv: 2012.08565"));
    assert!(output.contains("X-Custom = {A value}"));

    if std::env::var_os("LUMEN_BIBTEX_CHECK").is_some() {
        let classic = saved
            .iter()
            .filter(|item| {
                item.bibtex_data.as_ref().unwrap().entry_type.as_deref() != Some("customType")
            })
            .cloned()
            .collect::<Vec<_>>();
        let classic_output = BibTeXExporter.export_to_string(&classic, false).unwrap();
        fs::write(root.join("export.bib"), classic_output).unwrap();
        fs::write(
            root.join("export.aux"),
            "\\relax\n\\citation{*}\n\\bibstyle{plain}\n\\bibdata{export}\n",
        )
        .unwrap();
        let result = Command::new("bibtex")
            .arg("-terse")
            .arg("export")
            .current_dir(&root)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "bibtex failed: {} {}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        let bbl = fs::read_to_string(root.join("export.bbl")).unwrap();
        assert_eq!(bbl.matches("\\bibitem").count(), 13);
    }
    drop(db);
    fs::remove_dir_all(root).unwrap();
}
