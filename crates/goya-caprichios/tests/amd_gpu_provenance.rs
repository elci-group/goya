use std::collections::BTreeSet;

use goya_caprichios::amd_gpu_caprichio::{self, AUDIT_SOURCES};
use goya_caprichios::catalog::provenance::QualificationStatus;

#[test]
fn audited_facts_have_source_records_and_match_catalog_values() {
    let records = amd_gpu_caprichio::provenance().records;
    assert_eq!(records.len(), 11);

    let mut seen = BTreeSet::new();
    for record in records {
        record.validate().expect("provenance record is valid");
        assert_eq!(record.qualification, QualificationStatus::SourceVerified);
        assert_eq!(
            record.verified_on.as_deref(),
            Some(record.retrieved_on.as_str())
        );
        assert!(AUDIT_SOURCES.iter().any(|source| {
            source.url == record.source_url && source.checked_on == record.retrieved_on
        }));

        let facts = amd_gpu_caprichio::facts_for(&record.subject_id)
            .expect("provenance subject must name a catalog row");
        let (field, value) = record
            .fact
            .split_once('=')
            .expect("fact record includes the audited value");
        let catalog_value = match field {
            "compute_units" => facts.compute_units.to_string(),
            "matrix_int8" => facts.matrix_int8.to_string(),
            "matrix_fp16" => facts.matrix_fp16.to_string(),
            other => panic!("unexpected audited field: {other}"),
        };
        assert_eq!(value, catalog_value, "{} {field}", record.subject_id);
        assert!(seen.insert((record.subject_id, field.to_owned())));
    }

    assert!(seen.contains(&("Radeon RX 9070".into(), "compute_units".into())));
}
