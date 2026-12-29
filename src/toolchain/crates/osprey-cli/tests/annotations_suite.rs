//! Consolidated `annotations_suite` integration tests for osprey-cli.

#[path = "common/annotation_oracle.rs"]
mod annotation_oracle;
mod common;
#[path = "common/effect_execution.rs"]
mod effect_execution;
#[path = "common/outlined.rs"]
mod outlined;
#[path = "../../testkit.rs"]
mod testkit;

#[path = "annotations_suite/python_none_annotations.rs"]
mod python_none_annotations;
#[path = "annotations_suite/redundant_annotations.rs"]
mod redundant_annotations;
#[path = "annotations_suite/redundant_parameter_annotations.rs"]
mod redundant_parameter_annotations;
#[path = "annotations_suite/redundant_signature_annotations.rs"]
mod redundant_signature_annotations;
