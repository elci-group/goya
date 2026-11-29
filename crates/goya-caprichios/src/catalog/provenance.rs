//! Provenance records for catalog facts.
//!
//! This module defines a schema only. It deliberately contains no pre-populated
//! claims: each fact must be linked to evidence before being recorded.

use std::collections::BTreeSet;

/// Evidence level recorded for one catalog fact.
///
/// These levels describe the evidence attached to a record; they do not mean
/// that Caprichios itself performed a probe or qualification run.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum QualificationStatus {
    /// No review beyond recording a source has been performed.
    SourceRecorded,
    /// A reviewer checked that the cited source supports the stated fact.
    SourceVerified,
    /// The fact was measured in a documented lab environment.
    LabMeasured,
    /// The capability was exercised on a named target platform.
    PlatformQualified,
}

/// Evidence for one named fact about one catalog subject.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProvenanceRecord {
    /// Stable catalog identifier or other stable subject key.
    pub subject_id: String,
    /// Field path or concise assertion supported by the source.
    pub fact: String,
    /// Direct URL to the evidence used for this fact.
    pub source_url: String,
    /// Date the source was retrieved, in `YYYY-MM-DD` form.
    pub retrieved_on: String,
    /// Date this fact was last checked against the source, if reviewed.
    pub verified_on: Option<String>,
    /// Evidence level. This is a recorded claim, not runtime attestation.
    pub qualification: QualificationStatus,
}

impl ProvenanceRecord {
    pub fn validate(&self) -> Result<(), ProvenanceError> {
        if self.subject_id.trim().is_empty() {
            return Err(ProvenanceError::EmptySubject);
        }
        if self.fact.trim().is_empty() {
            return Err(ProvenanceError::EmptyFact);
        }
        if !is_https_url(&self.source_url) {
            return Err(ProvenanceError::InvalidSourceUrl);
        }
        if !is_iso_date(&self.retrieved_on) {
            return Err(ProvenanceError::InvalidRetrievedDate);
        }
        match (&self.verified_on, self.qualification) {
            (None, QualificationStatus::SourceRecorded) => {}
            (Some(date), status) if status >= QualificationStatus::SourceVerified => {
                if !is_iso_date(date) {
                    return Err(ProvenanceError::InvalidVerifiedDate);
                }
            }
            _ => return Err(ProvenanceError::VerificationDateRequired),
        }
        Ok(())
    }
}

/// A collection of fact-level provenance entries with duplicate detection.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CatalogProvenance {
    pub records: Vec<ProvenanceRecord>,
}

impl CatalogProvenance {
    pub fn validate(&self) -> Result<(), ProvenanceError> {
        let mut keys = BTreeSet::new();
        for record in &self.records {
            record.validate()?;
            if !keys.insert((record.subject_id.as_str(), record.fact.as_str())) {
                return Err(ProvenanceError::DuplicateFact);
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProvenanceError {
    EmptySubject,
    EmptyFact,
    InvalidSourceUrl,
    InvalidRetrievedDate,
    InvalidVerifiedDate,
    VerificationDateRequired,
    DuplicateFact,
}

fn is_https_url(url: &str) -> bool {
    let Some(authority_and_path) = url.strip_prefix("https://") else {
        return false;
    };
    let authority = authority_and_path
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    !authority.is_empty() && !url.bytes().any(|byte| byte.is_ascii_whitespace())
}

fn is_iso_date(date: &str) -> bool {
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    if !bytes
        .iter()
        .enumerate()
        .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit())
    {
        return false;
    }
    let year = date[0..4].parse::<u16>().ok();
    let month = date[5..7].parse::<u8>().ok();
    let day = date[8..10].parse::<u8>().ok();
    let (Some(year), Some(month), Some(day)) = (year, month, day) else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    day >= 1 && day <= days_in_month
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> ProvenanceRecord {
        ProvenanceRecord {
            subject_id: "gpu.amd.example".into(),
            fact: "compute_units".into(),
            source_url: "https://vendor.example/specification".into(),
            retrieved_on: "2026-11-28".into(),
            verified_on: Some("2026-11-28".into()),
            qualification: QualificationStatus::SourceVerified,
        }
    }

    #[test]
    fn validates_source_dates_and_review_level() {
        assert_eq!(record().validate(), Ok(()));
        let mut unreviewed = record();
        unreviewed.verified_on = None;
        unreviewed.qualification = QualificationStatus::SourceRecorded;
        assert_eq!(unreviewed.validate(), Ok(()));
    }

    #[test]
    fn rejects_invalid_sources_dates_and_missing_review_date() {
        let mut bad = record();
        bad.source_url = "http://vendor.example/specification".into();
        assert_eq!(bad.validate(), Err(ProvenanceError::InvalidSourceUrl));

        let mut bad = record();
        bad.retrieved_on = "2025-02-29".into();
        assert_eq!(bad.validate(), Err(ProvenanceError::InvalidRetrievedDate));

        let mut bad = record();
        bad.verified_on = None;
        assert_eq!(
            bad.validate(),
            Err(ProvenanceError::VerificationDateRequired)
        );
    }

    #[test]
    fn catalog_rejects_duplicate_subject_fact_pairs() {
        let first = record();
        let second = record();
        let catalog = CatalogProvenance {
            records: vec![first, second],
        };
        assert_eq!(catalog.validate(), Err(ProvenanceError::DuplicateFact));
    }

    #[test]
    fn accepts_leap_day_only_in_leap_years() {
        assert!(is_iso_date("2024-02-29"));
        assert!(!is_iso_date("2023-02-29"));
        assert!(!is_iso_date("2024-13-01"));
    }
}
