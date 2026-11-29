//! Deterministic property checks for draft catalog validation.
//!
//! This uses a tiny fixed-seed generator instead of an external property-test
//! crate. It characterizes metadata invariants only; it is not fuzzing and it
//! does not establish runtime or platform conformance.

use goya_caprichios::catalog;
use goya_caprichios::contract_validation::{validate_records, ContractRecord, Field, Problem};

fn next(seed: &mut u64) -> u64 {
    // xorshift64*: fixed and reproducible across platforms.
    *seed ^= *seed >> 12;
    *seed ^= *seed << 25;
    *seed ^= *seed >> 27;
    seed.wrapping_mul(0x2545_F491_4F6C_DD1D)
}

fn records() -> (Vec<&'static catalog::Definition>, Vec<String>) {
    let definitions: Vec<_> = catalog::definitions().collect();
    let contracts = definitions
        .iter()
        .map(|definition| definition.proposed_contract())
        .collect();
    (definitions, contracts)
}

#[test]
fn valid_catalog_records_remain_valid_under_seeded_permutations() {
    let (definitions, contracts) = records();
    let mut seed = 0x4341_5052_4943_4849;
    let mut order: Vec<_> = (0..definitions.len()).collect();

    for _case in 0..256 {
        for end in (1..order.len()).rev() {
            let selected = (next(&mut seed) as usize) % (end + 1);
            order.swap(end, selected);
        }
        let permutation: Vec<_> = order
            .iter()
            .map(|&index| ContractRecord {
                definition: definitions[index],
                contract: &contracts[index],
                version: definitions[index].version(),
            })
            .collect();
        assert_eq!(validate_records(&permutation), Ok(()));
    }
}

#[test]
fn seeded_single_field_corruptions_are_rejected_at_their_record() {
    let (definitions, contracts) = records();
    let mut seed = 0x5641_4C49_4441_5445;

    for _case in 0..definitions.len() * 2 {
        let index = (next(&mut seed) as usize) % definitions.len();
        let mut candidate: Vec<_> = definitions
            .iter()
            .enumerate()
            .map(|(record_index, definition)| ContractRecord {
                definition,
                contract: &contracts[record_index],
                version: definition.version(),
            })
            .collect();

        // Alternate two independent corruptions while preserving all other
        // catalog entries and fields.
        if next(&mut seed) & 1 == 0 {
            candidate[index].version = "999.0.0";
            let issues = validate_records(&candidate).expect_err("unsupported version accepted");
            assert!(issues.iter().any(|issue| {
                issue.index == index
                    && issue.field == Field::Version
                    && issue.problem == Problem::UnsupportedVersion
            }));
        } else {
            candidate[index].contract = "goya.wrong.scope.v1";
            let issues = validate_records(&candidate).expect_err("mismatched contract accepted");
            assert!(issues.iter().any(|issue| {
                issue.index == index
                    && issue.field == Field::Contract
                    && issue.problem == Problem::Mismatch
            }));
        }
    }
}
