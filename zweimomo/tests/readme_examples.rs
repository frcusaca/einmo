//! Every Rust example in the root `README.md` is type-checked here, so the
//! page a new user copies from cannot drift from the API it describes.
//!
//! `build.rs` extracts each block marked `<!-- compile-checked: NAME -->`;
//! each is included below inside a module that supplies whatever the example
//! deliberately leaves to the reader (their own crate, their own evaluator).
//! The example's test function is then named as a `fn()` value: that
//! type-checks its whole body against the real `einmo` API without running
//! it — the suites the examples open do not exist in this repository.
//!
//! To add an example: mark it in the README, add a module for it here, and
//! add its name to [`CHECKED`].

/// Stands in for the consumer crate's own evaluator module, which the
/// migration example reaches as `crate::evaluator`.
mod evaluator {
    /// A value the consumer's interpreter produced.
    pub struct Fir;

    pub struct UbcaEvaluator;

    impl UbcaEvaluator {
        pub fn evaluate(&self, source: &str) -> Result<Vec<Fir>, String> {
            if source.is_empty() {
                Err("empty input".to_string())
            } else {
                Ok(vec![Fir])
            }
        }
    }
}

mod quickstart {
    /// The reader's own crate.
    mod my_crate {
        pub fn render(source: &str) -> String {
            source.to_string()
        }
    }

    include!(concat!(env!("OUT_DIR"), "/readme_quickstart.rs"));
}

mod perspectives {
    include!(concat!(env!("OUT_DIR"), "/readme_perspectives.rs"));

    /// This example builds a real config rather than opening a suite, so it
    /// can simply be run.
    #[test]
    fn the_example_builds_a_config() {
        let config = config_with_a_perspective();
        assert_eq!(config.validation_level(), ValidationLevel::Output);
    }
}

mod migration_after {
    /// The consumer's formatting library.
    mod foolish_core {
        use crate::evaluator::Fir;

        pub fn clone_steppable(_fir: &Fir) -> Fir {
            Fir
        }

        pub struct FirSequencer;

        impl FirSequencer {
            pub fn format(_fir: &Fir) -> String {
                String::new()
            }
        }
    }

    include!(concat!(env!("OUT_DIR"), "/readme_migration_after.rs"));
}

mod release_gate {
    include!(concat!(env!("OUT_DIR"), "/readme_release_gate.rs"));
}

mod dev_compliance {
    include!(concat!(env!("OUT_DIR"), "/readme_dev_compliance.rs"));
}

/// Each example's entry point, named so its body is type-checked.
const TYPE_CHECKED: [fn(); 4] = [
    quickstart::snapshots_match_the_reviewed_baseline,
    migration_after::approval_all,
    release_gate::iron_grid_release_attestation,
    dev_compliance::dev_compliance_output_matches_checked,
];

/// The examples this file includes, in README order.
const CHECKED: [&str; 5] = [
    "quickstart",
    "perspectives",
    "migration_after",
    "release_gate",
    "dev_compliance",
];

/// Rust blocks the README carries that are deliberately NOT compiled: the
/// `Evaluator` trait definition quoted for reference, and the "before"
/// half of the migration appendix, which is insta code.
const DELIBERATELY_UNCHECKED: usize = 2;

#[test]
fn every_marked_readme_example_is_included_here() {
    let extracted: Vec<&str> = include_str!(concat!(env!("OUT_DIR"), "/readme_examples.list"))
        .lines()
        .collect();
    assert_eq!(
        extracted, CHECKED,
        "the README's compile-checked markers and this file's modules must agree"
    );
    assert_eq!(TYPE_CHECKED.len() + 1, CHECKED.len());
}

/// A new Rust block must be either compile-checked or consciously exempted;
/// it cannot slip in unverified.
#[test]
fn no_readme_rust_example_is_unchecked_by_accident() {
    let readme = include_str!("../../README.md");
    let rust_blocks = readme
        .lines()
        .filter(|line| line.trim() == "```rust")
        .count();
    assert_eq!(
        rust_blocks,
        CHECKED.len() + DELIBERATELY_UNCHECKED,
        "README.md has a Rust block that is neither marked compile-checked nor counted in DELIBERATELY_UNCHECKED"
    );
}
